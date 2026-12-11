use virtmach::{ *, interrupts::{ dom, SoftInterrupt } };
#[cfg(feature = "compile")]
use virtmach::interrupts::SoftInterruptFunction;
use crate::{ NODE_MAX, NodeIdx, BorderIdx, SizeW, SizeH, Offset };
use crate::dom::{ DOM, ContentContainer, Ret };
use crate::surface::Surface;
use crate::node::{ Direction, Alignment, Visibility };

/// Manipulates the DOM, see virtmach's `interrupts::dom` for the function table.
///
/// Node indices that are out of range are ignored by the setters and read as 0 / NODE_MAX by the
/// getters, like everywhere else in the DOM. Ids point into the program's strings, so they stay
/// valid as long as that program is loaded.
pub struct IntDom <'a> {
    pub dom: &'a mut DOM,
    /// The media pages are loaded from, and the target of `render`. A pointer, not a `&mut`: the
    /// surface interrupt is handed the same surface in the same call to `VirtMach::run`. They are
    /// only ever called one after the other, never reentrantly, so one is never used while the
    /// other is mid-call.
    pub surface: *mut Surface    
}

impl IntDom <'_> {
    fn node(vm: &mut VirtMach) -> NodeIdx {
        let atom = vm.stack_pop();
        if atom < 0 || atom > NODE_MAX as VMAtom { NODE_MAX } else { atom as NodeIdx }
    }

    fn offsets(vm: &mut VirtMach) -> [Offset; 4] {
        [vm.stack_pop() as Offset, vm.stack_pop() as Offset, vm.stack_pop() as Offset, vm.stack_pop() as Offset]
    }

    fn load(dom: &mut DOM, page: crate::media::page::Page) -> VMAtom {
        if page.source == 255 { return 0; }
        // No dom.reload: that would restart the program that is calling.
        matches!(dom.from(page.content), Ret::Ok) as VMAtom
    }
}

impl SoftInterrupt for IntDom <'_> {
    fn name(&self) -> &str {
        return dom::NAME;
    }

    #[cfg(feature = "compile")]
    fn functions(&self) -> &'static [SoftInterruptFunction<'static>] where Self:Sized {
        return &dom::FUNCTIONS;
    }

    fn call(&mut self, vm: &mut VirtMach) {
        let op = vm.stack_pop();

        match op {
            0 => {
                let db_idx = vm.stack_pop();
                let idx = self.dom.find_by_id(vm.get_str(db_idx as u8));
                vm.stack_push(idx as VMAtom);
            }
            1 => { let n = IntDom::node(vm); vm.stack_push(self.dom.node_ref(n).first_child as VMAtom); }
            2 => { let n = IntDom::node(vm); vm.stack_push(self.dom.node_ref(n).next_sibling as VMAtom); }
            3 => { let (p, c) = (IntDom::node(vm), IntDom::node(vm)); self.dom.set_child(p, c); }
            4 => { let (n, s) = (IntDom::node(vm), IntDom::node(vm)); self.dom.set_sibling(n, s); }
            5 => { let n = IntDom::node(vm); self.dom.remove_child(n); }
            6 => { let n = IntDom::node(vm); self.dom.remove_sibling(n); }
            7 => { let n = IntDom::node(vm); self.dom.remove(n); }
            8 => {
                let (n, db_idx) = (IntDom::node(vm), vm.stack_pop());
                let text = vm.get_str(db_idx as u8);
                #[cfg(feature = "alloc")]
                self.dom.set_content(n, ContentContainer::Str(text));
                #[cfg(not(feature = "alloc"))]
                self.dom.set_content(n, ContentContainer::Raw { raw: text.as_ptr(), len: text.len() });
            }
            9 => {
                let (n, db_idx) = (IntDom::node(vm), vm.stack_pop());
                let id = vm.get_str(db_idx as u8);
                self.dom.set_id(n, id.as_ptr(), id.len());
            }
            10 => {
                let n = IntDom::node(vm);
                let (w, h) = (vm.stack_pop() as SizeW, vm.stack_pop() as SizeH);
                self.dom.node_ref_mut(n).set_width(w);
                self.dom.node_ref_mut(n).set_height(h);
            }
            11 => {
                let n = IntDom::node(vm);
                let size = self.dom.node_ref(n).plot.size;
                vm.stack_push(size.width as VMAtom);
                vm.stack_push(size.height as VMAtom);
            }
            12 => { let n = IntDom::node(vm); let v = IntDom::offsets(vm); self.dom.set_padding(n, v); }
            13 => { let n = IntDom::node(vm); let v = IntDom::offsets(vm); self.dom.set_margin(n, v); }
            14 => {
                let (_n, _border_idx) = (IntDom::node(vm), vm.stack_pop() as BorderIdx);
                // Borders are ninepatch based, without the feature this is a no-op.
                #[cfg(feature = "ninepatch")]
                self.dom.set_border(_n, _border_idx);
            }
            15 => {
                let n = IntDom::node(vm);
                let (fw, fh) = (vm.stack_pop(), vm.stack_pop());
                self.dom.node_ref_mut(n).set_flex(fw.clamp(0, 255) as u8, fh.clamp(0, 255) as u8);
            }
            16 => {
                let n = IntDom::node(vm);
                let d = if vm.stack_pop() == 0 { Direction::Horizontal } else { Direction::Vertical };
                self.dom.node_ref_mut(n).set_direction(d);
            }
            17 => {
                let n = IntDom::node(vm);
                let a = match vm.stack_pop() { 1 => Alignment::Center, 2 => Alignment::End, 3 => Alignment::Stretch, _ => Alignment::Start };
                self.dom.node_ref_mut(n).set_alignment(a);
            }
            18 => {
                let n = IntDom::node(vm);
                let v = if vm.stack_pop() == 0 { Visibility::Hidden } else { Visibility::Visible };
                self.dom.node_ref_mut(n).set_visibility(v);
            }
            19 => { let n = IntDom::node(vm); vm.stack_push(self.dom.node_ref(n).visibility() as VMAtom); }
            20 => {
                let _n = IntDom::node(vm);
                // Positions are only kept with the inspect feature.
                #[cfg(feature = "inspect")]
                let area = if _n < NODE_MAX { self.dom.positions.areas[_n as usize].0 } else { Default::default() };
                #[cfg(not(feature = "inspect"))]
                let area = crate::Area::default();
                vm.stack_push(area.point.x as VMAtom);
                vm.stack_push(area.point.y as VMAtom);
                vm.stack_push(area.size.width as VMAtom);
                vm.stack_push(area.size.height as VMAtom);
            }
            21 => { vm.stack_push(self.dom.new_node() as VMAtom); }
            // Same as the page command: the runtime restarts the program.
            22 => { self.dom.reload = true; }
            23 => { self.dom.clear(); }
            24 => {
                let page_idx = vm.stack_pop();
                let ok = { let page = unsafe { &mut *self.surface }.media.get_page(crate::media::Identifier::Index(page_idx as u8)); IntDom::load(self.dom, page) };
                vm.stack_push(ok);
            }
            25 => {
                let db_idx = vm.stack_pop();
                let ok = { let page = unsafe { &mut *self.surface }.media.get_page(crate::media::Identifier::Name(vm.get_str(db_idx as u8))); IntDom::load(self.dom, page) };
                vm.stack_push(ok);
            }
            // Lays out and draws the whole DOM right away, not just the VM's clipping area.
            26 => {
                let dom = &mut *self.dom;
                let surface = unsafe { &mut *self.surface };
                let clip = surface.clip;
                surface.clip.reset(surface.width, surface.height);
                surface.clear(0);
                surface.update(dom);
                surface.clip = clip;
            }
            _ => { vm.error = RuntimeError::UnimplementedInterruptFunc(dom::NAME, op); }
        }
    }
}
