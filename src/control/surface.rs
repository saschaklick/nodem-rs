use crate::{*, surface::Surface, media::{ Media, Identifier }, control::{ Control, IControl, IControlLoader }};

#[repr(u8)]
enum Ret {
    Ok = 0,
    IllegalCommand = 1
}

impl IControl for Surface {    
    fn process_line(&mut self, line: &str, _media: &Media, res: &mut dyn core::fmt::Write) -> (bool, core::fmt::Result) {
        let prefix = "@";
        if line.starts_with(prefix){
            let surface = self;                   
            let mut split = line[prefix.len()..].split(",");
            let cmd = split.next();
            let mut text = "";            
            let values = [0;8].map(|_| {
                let item = split.next();
                if item.is_some() { text = item.unwrap() };
                item.unwrap_or("0").parse().unwrap_or(0)
            });            
            let color = Color::parse(text).unwrap_or(Color::TRANSPARENT);
            let mut ret = Ret::Ok;
            match cmd.unwrap_or("").trim() {
                "c" => { surface.clear(color); }
                "p" => { surface.draw_pixel(Point{ x: values[0] as PosX, y: values[1] as PosY }, color); }
                "r" => { surface.draw_rect(Area { point: Point{ x: values[0] as PosX, y: values[1] as PosY }, size : Size { width: values[2], height: values[3] } }, color); }
                "f" => { surface.fill_rect(Area { point: Point{ x: values[0] as PosX, y: values[1] as PosY }, size : Size { width: values[2], height: values[3] } }, color); }
                "t" => { surface.draw_text(Identifier::Index(values[2] as u8), text, Point { x: values[0] as PosX, y: values[1] as PosY }); }
                "T" => { let size = surface.get_text_size(Identifier::Index(values[0] as u8), text); return (true, res.write_fmt(format_args!("{},{}", size.width, size.height))); }
                "i" => { surface.draw_image(Identifier::Both(values[2] as u8, text), Point { x: values[0] as PosX, y: values[1] as PosY }, None); }
                "b" => { surface.draw_border(values[4] as u8, Area { point: Point{ x: values[0] as PosX, y: values[1] as PosY }, size : Size { width: values[2], height: values[3] } }, None); }
                "l" => { surface.draw_line(Point{ x: values[0] as PosX, y: values[1] as PosY }, Point{ x: values[2] as PosX, y: values[3] as PosY }, color); },                
                "C" => { surface.palette[0] = core::cmp::min(values[0], u8::MAX as u16) as ColorType; surface.palette[1] = core::cmp::min(values[1], u8::MAX as u16) as ColorType; }
                "init" => { surface.clear(0); surface.media.clear(); }  
                "pbm" => { if let Err(e) = surface.to_pbm(values[1], res) { return (true, Err(e)); } }                              
                #[cfg(feature = "inspect")]
                "inspect" => { return (true, surface.media.inspect(255, res)); }
                _ => { ret = Ret::IllegalCommand; }
            }
            Control::send_result(prefix, ret as u8, res)
        } else{
            (false, Ok(()))               
        }
    }

    fn get_loader(&mut self) -> Option<&mut dyn IControlLoader> { Some(self) }
}

/// Netpbm plain-text flavour, fixed by the colour mode: `P1` (PBM, 1 = black) for 1 bit surfaces,
/// `P3` (PPM, 8 bit per channel) for all colour modes.
#[cfg(not(any(nodem_mode = "rgb332", nodem_mode = "rgb444", nodem_mode = "rgb555", nodem_mode = "rgb565", nodem_mode = "rgb666", nodem_mode = "rgb24")))]
mod netpbm {
    use crate::*;
    pub const SEPARATED: bool = false;
    pub fn header(w: PosX, h: PosY, res: &mut dyn core::fmt::Write) -> core::fmt::Result { write!(res, "P1\r\n{} {}\r\n", w, h) }
    /// Writes one pixel into `tok` and returns its length.
    pub fn pixel(rgb: [u8; 3], tok: &mut [u8; 12]) -> usize {
        // Palette index 0 is the dark colour.
        tok[0] = if rgb[0] < 128 { b'1' } else { b'0' };
        1
    }
}

#[cfg(any(nodem_mode = "rgb332", nodem_mode = "rgb444", nodem_mode = "rgb555", nodem_mode = "rgb565", nodem_mode = "rgb666", nodem_mode = "rgb24"))]
mod netpbm {
    use crate::*;
    pub const SEPARATED: bool = true;
    pub fn header(w: PosX, h: PosY, res: &mut dyn core::fmt::Write) -> core::fmt::Result { write!(res, "P3\r\n{} {}\r\n255\r\n", w, h) }
    pub fn pixel(rgb: [u8; 3], tok: &mut [u8; 12]) -> usize {
        let mut n = 0usize;
        for (c, v) in rgb.iter().enumerate() {
            if c > 0 { tok[n] = b' '; n += 1; }
            if *v >= 100 { tok[n] = b'0' + v / 100; n += 1; }
            if *v >= 10 { tok[n] = b'0' + v / 10 % 10; n += 1; }
            tok[n] = b'0' + v % 10; n += 1;
        }
        n
    }
}

impl Surface {
    /// Dumps the framebuffer as a plain (ASCII) Netpbm image (see `netpbm`), lines wrapped at 70
    /// characters as the spec asks. The caller appends the usual `@0` status line.
    /// `reduce` 0 or 1 sends the full resolution, any other value shrinks the image to 1/reduce by
    /// averaging each reduce x reduce block (edge blocks use the pixels that exist).
    fn to_pbm(&self, reduce: u16, res: &mut dyn core::fmt::Write) -> core::fmt::Result {
        const MAX_LINE: usize = 70;
        let r = core::cmp::max(reduce as usize, 1);
        let (sw, sh) = (self.width as usize, self.height as usize);
        let (w, h) = ((sw + r - 1) / r, (sh + r - 1) / r);
        netpbm::header(w as PosX, h as PosY, res)?;
        for y in 0..h {
            let mut line_len = 0usize;
            for x in 0..w {
                let mut tok = [0u8; 12];
                let (x0, y0) = (x * r, y * r);
                let (x1, y1) = (core::cmp::min(x0 + r, sw), core::cmp::min(y0 + r, sh));
                let mut sum = [0u32; 3];
                for sy in y0..y1 { for sx in x0..x1 {
                    let rgb = Color::to_rgb(self.get_pixel(Point { x: sx as PosX, y: sy as PosY }));
                    for c in 0..3 { sum[c] += rgb[c] as u32; }
                } }
                let count = ((x1 - x0) * (y1 - y0)) as u32;
                let n = netpbm::pixel(sum.map(|v| (v / count) as u8), &mut tok);
                if netpbm::SEPARATED {
                    // Colour tokens are blank separated; wrap instead of separating at the line end.
                    if line_len > 0 {
                        if line_len + 1 + n > MAX_LINE { res.write_str("\r\n")?; line_len = 0; } else { res.write_char(' ')?; line_len += 1; }
                    }
                } else if line_len + n > MAX_LINE {
                    // Bits need no separator, so only wrap.
                    res.write_str("\r\n")?; line_len = 0;
                }
                res.write_str(core::str::from_utf8(&tok[..n]).unwrap_or(""))?;
                line_len += n;
            }
            res.write_str("\r\n")?;
        }
        Ok(())
    }
}
