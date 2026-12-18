use crate::*;
use crate::surface::*;
use crate::media::*;
use crate::control::*;
#[cfg(feature = "vm")]
use virtmach::{self, VirtMach, ProgramLoad, interrupt_set, interrupts::SoftInterrupt};
#[cfg(feature = "vm")]
use crate::int_surface::IntSurface;
#[cfg(all(feature = "vm", feature = "dom"))]
use crate::int_dom::IntDom;
#[cfg(feature = "vm")]
extern crate alloc;
#[cfg(feature = "vm")]
use alloc::boxed::Box;

#[cfg(feature = "vm")]
pub const VM_INTERRUPT_CNT: usize = 16;

#[cfg(feature = "vm")]
interrupt_set!(vm_interrupt_set = [math, proc, string, surface => _, dom => _]);

struct RuntimePrivate {    
}

impl RuntimePrivate {
    const INTRO_WAIT: usize = 16;       

    fn intro (surface: &mut Surface, loop_cnt: usize) -> usize {                
        let size = surface.get_image_size(Identifier::Index(SYS_LOGO));
        let mid = (surface.height as PosY - size.height as PosY) / 2;
        let dist = core::cmp::max(surface.height as usize, 0);        
        let step = core::cmp::max(dist / 64, 1);
        if loop_cnt < (dist / step) + RuntimePrivate::INTRO_WAIT {
            if loop_cnt == 0 || (loop_cnt > RuntimePrivate::INTRO_WAIT && loop_cnt < (dist / step + RuntimePrivate::INTRO_WAIT)) {                
                let y = if loop_cnt < RuntimePrivate::INTRO_WAIT { 0 } else { (loop_cnt - RuntimePrivate::INTRO_WAIT) as PosY } * step as PosY;                
                surface.clear(0);                                                
                surface.draw_image(Identifier::Index(SYS_LOGO), Point { x: (surface.width as PosX - size.width as PosX) / 2, y: mid + y }, None);     
            }                   
            0
        }else{            
            core::cmp::min(2, loop_cnt - (dist / step + RuntimePrivate::INTRO_WAIT))
        }
    }

    fn popup (surface: &mut Surface, message: &str) {                    
        let font = 0;        
        let text_size = surface.get_text_size(Identifier::Index(font), message);
        let size = Size { width: surface.width, height: text_size.height.saturating_add(8) };
        //let point = Point { x: (surface.width / 2).saturating_sub(size.width / 2) as PosX, y: (surface.height / 2).saturating_sub(size.height / 2) as PosY };
        let point = Point { x: (surface.width / 2).saturating_sub(size.width / 2) as PosX, y: (surface.height).saturating_sub(size.height) as PosY };
        surface.fill_rect(Area { point: Point { x: point.x, y: point.y }, size: Size { width: size.width, height: size.height } }, 0);
        surface.draw_rect(Area { point: Point { x: point.x + 1, y: point.y + 1 }, size: Size { width: size.width - 2, height: size.height - 2 } }, 1);        
        surface.draw_text(media::Identifier::Index(font), message, Point { x: 4, y: point.y + 4 });
    }
}

pub static PKG_SYS: &'static [u8] = include_bytes!("sys.pkg");

pub trait Runtime {
    fn run(&mut self) -> bool;

    fn run_cnt(&self) -> usize;

    fn process_command(&mut self, input: &[u8], res: &mut dyn core::fmt::Write, external_listener: &mut dyn IControl) -> (usize, core::fmt::Result);
}

struct Demo {
    activate: bool 
}

#[cfg(feature = "demo")]
impl Demo {
    fn popup (&self, surface: &mut Surface, loop_cnt: usize) {                    
        if (loop_cnt % 400) > 350 {
            let text = "DEMO";
            let size = surface.get_text_size(Identifier::Index(0), text);
            surface.fill_rect(Area { point: Point { x: 0, y: 0 }, size: Size { width: size.width + 1, height: size.height + 1 } }, 0);        
            surface.draw_text(Identifier::Index(0), text, Point { x: 0, y: 0 });
        }        
    }
    
    fn cursor (&self, surface: &mut Surface, point: Point) {
        surface.draw_image(Identifier::Index(SYS_POINTER), point, None);
    }       
}

impl IControl for Demo {    
    fn process_line(&mut self, line: &str, _media: &Media, res: &mut dyn core::fmt::Write) -> (bool, core::fmt::Result) {                                    
        if line == "demo" {
            self.activate = !self.activate;
            let _ = res.write_str("0");
            (true, Ok(()))
        }else{
            (false, Ok(()))
        }
    }
}

pub struct Env <'a>{
    loop_cnt: usize,
    pub status_message: Option<&'a str>,
    
    pub surface: Surface,
    #[cfg(feature = "dom")]
    pub dom: dom::DOM,    
    pub control: Option<Control>,

    #[cfg(feature = "demo")]
    demo: Demo,

    #[cfg(feature = "vm")]
    pub vm: VirtMach<'a>,    
    #[cfg(feature = "vm")]
    vm_clip: Clip,
    #[cfg(feature = "vm")]
    vm_interrupts: [Option<Box<dyn SoftInterrupt>>; VM_INTERRUPT_CNT],
    /// Asked once per frame before the vm runs; returning false skips the vm for this frame
    /// (rendering carries on). Lets a platform honor time waits and the time tick.
    #[cfg(feature = "vm")]
    pub vm_gate: Option<fn(&VirtMach) -> bool>,
    /// The most instructions the vm runs in a frame (1 to step through a program).
    #[cfg(feature = "vm")]
    pub vm_max_ops: usize,
}

impl Env<'_> {
    pub fn new(buf: & mut [u8], width: SizeW, height: SizeH) -> Self {
        Self {
            loop_cnt: 0,
            status_message: None,
            surface: Surface::new(buf, width, height),
            #[cfg(feature = "dom")]
            dom: dom::DOM::default(),
            control: Some(Control::default()),
            #[cfg(feature = "demo")]
            demo: Demo { activate: false },
            #[cfg(feature = "vm")]
            vm: VirtMach::new(),
            #[cfg(feature = "vm")]
            vm_clip: Clip { p0: Point { x: 0, y: 0 }, p1: Point { x: width as PosX, y: height as PosY } },
            #[cfg(feature = "vm")]
            vm_interrupts: Default::default(),
            #[cfg(feature = "vm")]
            vm_gate: None,
            #[cfg(feature = "vm")]
            vm_max_ops: 1024,
        }        
    }

    /// Replaces the built-in VM interrupt at `index` (e.g. with a platform-specific gpio/uart/i2c implementation).
    #[cfg(feature = "vm")]
    pub fn set_vm_interrupt(&mut self, index: usize, interrupt: Box<dyn SoftInterrupt>) {
        self.vm_interrupts[index] = Some(interrupt);
    }
}

impl Runtime for Env<'_> {
    fn run(&mut self) -> bool {
        if self.loop_cnt == 0 {
            self.surface.media.load_pkg(PKG_SYS.as_ptr(), PKG_SYS.len(), 0);            
        }

        let intro_res = RuntimePrivate::intro(&mut self.surface, self.loop_cnt);
        if intro_res == 1 {
            let mut init = false;
            #[cfg(feature = "dom")]
            {
                let page = self.surface.media.get_page(Identifier::Index(0));
                if page.source != 255 {
                    self.dom.from(page.content);                    
                    //init = true;
                }
            }
            #[cfg(feature = "vm")]
            if !init {
                let program = self.surface.media.get_program(Identifier::Index(0));            
                self.vm.load_program(program);
                self.vm.state = virtmach::Runtime::Run;
            }
        }
        if intro_res > 1 {                             
            if self.control.is_some() && self.control.as_ref().unwrap().is_loader_busy() {
                let control = self.control.as_mut().unwrap();
                self.surface.draw_progress_screen(control.get_loader_progress(255).unwrap_or(0).try_into().unwrap_or(0), control.get_loader_error() as u8);            
            }else{
                let clip = self.surface.clip;
                #[cfg(feature = "vm")]
                {                    
                    if self.vm.cycle_cnt == 0 {
                        self.vm_clip.reset(self.surface.width, self.surface.height);
                    }
                    self.surface.clip = self.vm_clip;

                    // Built-in interrupts sit at their fixed INDEX, the rest is dummy unless set_vm_interrupt fills it.
                    let surface_ptr: *mut Surface = &mut self.surface;
                    #[cfg(feature = "dom")]
                    let mut int_dom = IntDom { dom: &mut self.dom, surface: surface_ptr };
                    #[cfg(feature = "dom")]
                    let int_dom_ref: &mut dyn SoftInterrupt = &mut int_dom;
                    #[cfg(not(feature = "dom"))]
                    let int_dom_ref: &mut dyn SoftInterrupt = &mut virtmach::interrupts::dummy::Interrupt {};

                    vm_interrupt_set!(let interrupts, &mut IntSurface { surface: unsafe { &mut *surface_ptr } }, int_dom_ref);
                    for (index, interrupt) in self.vm_interrupts.iter_mut().enumerate() {
                        if let (Some(interrupt), true) = (interrupt, index < interrupts.len()) {
                            interrupts[index] = interrupt.as_mut();
                        }
                    }

                    if self.vm_gate.map_or(true, |gate| gate(&self.vm)) {
                        self.vm.run(self.vm_max_ops, interrupts);                        
                        if self.vm.state == virtmach::Runtime::Stp {                            
                            match self.vm.prog_load {
                                ProgramLoad::None => {}
                                _ => {                                
                                    let program = match self.vm.prog_load {
                                        ProgramLoad::ByNumber(index, _keep_stack) => self.surface.media.get_program(Identifier::Index(index as u8)),
                                        ProgramLoad::ByName(index, _keep_stack) => self.surface.media.get_program(Identifier::Name(self.vm.get_str(index))),
                                        _ => self.surface.media.get_program(Identifier::Index(255))
                                    };                                            
                                    if program.source == 255 {
                                        self.vm.set_error("requested program not found");
                                    }else{
                                        self.vm.load_program(program);                                        
                                    }                                     
                                }                                
                            }
                        }
                        if self.vm.state == virtmach::Runtime::Err {
                            self.status_message = Some("VM Error");
                        }
                    }
                    self.vm_clip = self.surface.clip;
                    self.surface.clip.reset(self.surface.width, self.surface.height);
                }
                #[cfg(feature = "dom")]
                {                    
                    #[cfg(feature = "vm")]
                    {
                        if self.dom.reload == true {
                            self.vm.reset();
                            self.dom.reload = false;
                        }
                        match self.vm.state {
                            virtmach::Runtime::Ini | virtmach::Runtime::Stp => {
                                self.surface.clear(0);
                                self.surface.update(&mut self.dom); 
                            }
                            _ => {}
                        }
                    }
                    #[cfg(not(feature = "vm"))]
                    {
                        self.surface.clear(0);
                        self.surface.update(&mut self.dom); 
                    }
                }
                self.surface.clip = clip;
                
                // Opt-in: redrawn every frame, so on a display where each frame costs a physical
                // refresh (e-paper) even a static page would never stop refreshing.
                #[cfg(feature = "demo")]
                if self.demo.activate {
                    // let x = (self.surface.width as f32 / 2.0) + (((self.loop_cnt as f32) / 10.0).cos() * self.surface.width as f32 / 2.5);
                    // let y = (self.surface.height as f32 / 2.0) + (((self.loop_cnt as f32) / 10.0).sin() * self.surface.height as f32 / 2.5);
                    // Integer motion, no trig: x slides 0..32 and back (a triangle wave, 64
                    // frames a round); y swings +-4 around the middle every 60 frames as two
                    // parabolic arcs, one up and one down - where they meet, both have the
                    // same slope, so it moves like a sine: no corners, unlike a bounce.
                    const HALF: i32 = 30;
                    const SWING: i32 = 4;
                    let t = (self.loop_cnt % (64 * 2 * HALF as usize)) as i32;
                    let p = t % 64;
                    let x = if p < 32 { p } else { 64 - p };
                    let u = t % (2 * HALF);
                    let (u, dir) = if u < HALF { (u, -1) } else { (u - HALF, 1) };
                    let y = dir * ((4 * SWING * u * (HALF - u) + HALF * HALF / 2) / (HALF * HALF));
                    self.demo.cursor(&mut self.surface, Point { x: x as PosX, y: y as PosY });
                }
            }

            #[cfg(feature = "demo")]
            if self.demo.activate {
                self.demo.popup(&mut self.surface, self.loop_cnt);
            }
            
            if self.status_message.is_some() && self.surface.width >= 96 && self.surface.height >= 16 {
                RuntimePrivate::popup(&mut self.surface, self.status_message.unwrap());            
            }
        }

        self.loop_cnt = self.loop_cnt.checked_add(1).unwrap_or(self.surface.height as usize + RuntimePrivate::INTRO_WAIT);       

        true
    }

    fn run_cnt(&self) -> usize {
        return self.loop_cnt;
    }

    fn process_command(&mut self, input: &[u8], mut res: &mut dyn core::fmt::Write, external_listener: &mut dyn IControl) -> (usize, core::fmt::Result) {        
        if self.control.is_some() {            
            self.control.as_mut().unwrap().process(input, &mut self.surface, &mut [
                Some(external_listener),
                #[cfg(not(feature = "dom"))]
                None,
                #[cfg(feature = "dom")]
                Some(&mut self.dom),
                #[cfg(not(feature = "vm"))]
                None,
                #[cfg(feature = "vm")]
                Some(&mut self.vm),
                Some(&mut self.demo)
            ], &mut res)
        }else{
            log::error!("no listener available");
            (input.len(), Ok(()))
        }        
    }
}