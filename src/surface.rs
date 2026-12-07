use core::cmp;
use crate::*;
use crate::media::*;

pub mod image;
pub mod font;
pub mod ninepatch;

pub const IMAGE:       char = 0x01 as char;
pub const FONT:        char = 0x02 as char;
pub const DRAWING:     char = 0x03 as char;
pub const TYPESETTING: char = 0x04 as char;
pub const COLOR:       char = 0x05 as char;

#[derive(Copy, Clone)]
pub struct Clip {
    pub p0: Point,
    pub p1: Point
}
impl Default for Clip {
    fn default() -> Self {
        Clip { p0: Point { x: 0, y: 0 }, p1 : Point { x : PosX::MAX, y: PosY::MAX } }
    }   
}
impl Clip {    
    pub fn reset(&mut self, width: SizeW, height: SizeH) {
        self.p0.x = 0;
        self.p0.y = 0;
        self.p1.x = width as PosX;
        self.p1.y = height as PosY;
    }
}

pub struct Surface {
    pub framebuffer: *mut [u8],
    pub width: SizeW,
    pub height: SizeH,
    pub palette: [ColorType;2],
    pub clip: Clip,
    pub media: Media    
}
impl Surface {
    pub fn new(framebuffer: *mut [u8], width: SizeW, height: SizeH) -> Self {        
        let ret = Self { framebuffer: framebuffer, width: width, height: height, palette: crate::Color::COLORS, clip: Clip { p0: Point { x: 0, y: 0 }, p1: Point { x: width as PosX, y: height as PosY } }, media: Media::default() };        
        return ret;
    }

    /// Bytes of the pixels of a `width` x `height` framebuffer; with the "stencil" feature the
    /// stencil (one bit per pixel) follows them.
    pub const fn pixel_buffer_size(width: SizeW, height: SizeH) -> usize {
        (width as usize * height as usize * Color::BITS_PER_PIXEL + 7) / 8
    }

    /// Bytes of the stencil of a `width` x `height` framebuffer.
    pub const fn stencil_buffer_size(width: SizeW, height: SizeH) -> usize {
        (width as usize * height as usize + 7) / 8
    }

    /// Bytes a framebuffer of `width` x `height` needs: pixels, then (with "stencil") the stencil.
    /// A surface resized to another size needs a framebuffer of that size.
    pub const fn framebuffer_size(width: SizeW, height: SizeH) -> usize {
        Self::pixel_buffer_size(width, height) + if cfg!(feature = "stencil") { Self::stencil_buffer_size(width, height) } else { 0 }
    }

    pub fn resize(self: &mut Self, framebuffer: *mut [u8], width: SizeW, height: SizeH){
        self.framebuffer = framebuffer;
        self.width = width;
        self.height = height;
        self.clip.reset(self.width, self.height);    
    }

    pub fn clear(self: &Self, color: ColorType) {        
        if color == Color::TRANSPARENT { return; }
        self.fill_rect(Area { point: Point { x: 0, y: 0 }, size: Size { width: self.width, height: self.height } }, color);
        #[cfg(feature = "stencil")]
        self.set_stencil(false);
    }

    #[cfg(feature = "stencil")]
    pub fn set_stencil(self: &Self, clear: bool) {
        let framebuffer = unsafe { self.framebuffer.as_mut().unwrap() };
        let stencil = Self::pixel_buffer_size(self.width, self.height);
        framebuffer[stencil..].fill(if clear { 0xff } else { 0x00 });
    }

    pub fn set_clip(&mut self, p_0: Point, p_1: Point) {
        self.clip.p0 = p_0;
        self.clip.p1 = p_1;
    }
    
    pub fn draw_pixel(&self, p: Point, color: ColorType) {                                        
        if color == Color::TRANSPARENT { return; }
        if p.x < self.clip.p0.x || p.y < self.clip.p0.y || p.x >= self.clip.p1.x || p.y >= self.clip.p1.y {
            return;
        }
        
        self.draw_pixel_unsafe(p, color);
    }
    
    pub fn draw_hline(&self, p: Point, length: SizeW, color: ColorType) {    
        if color == Color::TRANSPARENT { return; }
        if length <= 0 || p.y < 0 || p.y >= self.height as PosY {
            return;
        }
        let mut p_d = Point { x: 0, y: p.y };
        for x_i in cmp::max(p.x, self.clip.p0.x) .. cmp::min(p.x + length as PosX, self.clip.p1.x) {
            p_d.x = x_i;
            self.draw_pixel(p_d, color);
        }
    }
    
    pub fn draw_vline(&self, p: Point, length: SizeH, color: ColorType) {    
        if color == Color::TRANSPARENT { return; }
        if length <= 0 || p.y < 0 || p.y >= self.height as PosY {
            return;
        }
        let mut p_d = Point { x: p.x, y: 0 };
        for y_i in cmp::max(p.y, self.clip.p0.y) .. cmp::min(p.y + length as PosY, self.clip.p1.y) {
            p_d.y = y_i;
            self.draw_pixel(p_d, color);
        }
    }
    
    pub fn draw_rect(&self, a: Area, color: ColorType) {
        if color == Color::TRANSPARENT { return; }
        if a.size.width >= 2 {
            self.draw_hline(a.point, a.size.width as SizeW, color);
            if a.size.height > 1 && a.size.height as PosY - 1 < self.height as PosY - a.point.y {
                self.draw_hline(Point { x: a.point.x, y: a.point.y + a.size.height as PosY - 1 }, a.size.width as SizeW, color);
            }
        }
        if a.size.height >= 2 {
            self.draw_vline(a.point, a.size.height as SizeH - 1, color);
            if a.size.width > 1 && a.size.width as PosX - 1 < self.width as PosX - a.point.x {
                self.draw_vline(Point { x: a.point.x + a.size.width as PosX - 1, y: a.point.y + 1 }, a.size.height - 2, color);
            }
        }
    }
    
    pub fn fill_rect(&self, a: Area, color: ColorType) {
        if color == Color::TRANSPARENT { return; }
        if a.size.width >= 1 && a.size.height > 0 {
            for y in cmp::max(a.point.y, 0) .. cmp::min(a.point.y + a.size.height as PosY, self.height as PosY) {                
                self.draw_hline(Point { x: a.point.x, y }, a.size.width, color);
            }
        }
    }

    pub fn draw_line(&self, p_0: Point, p_1: Point, color: ColorType) {
        if color == Color::TRANSPARENT { return; }
        let dx = (p_1.x - p_0.x).abs();
        let sx = if p_0.x < p_1.x { 1 } else { -1 };
        let dy = -(p_1.y - p_0.y).abs();
        let sy = if p_0.y < p_1.y { 1 } else { -1 };
        let mut error = dx + dy;
        let mut p = p_0.clone();
        
        let mut steps_left = 2 * (u16::MAX as u32 + 1);    
        loop {
            if steps_left == 0 { break; }
            steps_left -= 1;
            self.draw_pixel(p, color);            
            let e2 = 2 * error;
            if e2 >= dy {
                if p.x == p_1.x { break; }
                error = error + dy;
                p.x = p.x + sx;
            }
            if e2 <= dx {
                if p.y == p_1.y { break; }
                error = error + dx;
                p.y = p.y + sy;
            }
        }
    }

    pub fn draw_progress_screen(&self, progress: u8, state: u8) {
        self.clear(0);
            
        if progress < u8::MAX {
            self.draw_rect(Area { point: Point { x: 8,  y: ((self.height / 2).saturating_sub(3)) as PosY }, size: Size { width: self.width.saturating_sub(16), height: 5 } }, 1);
            self.fill_rect(Area { point: Point { x: 10, y: ((self.height / 2).saturating_sub(1)) as PosY }, size: Size { width: self.width.saturating_sub(18) as SizeW * progress as SizeW / u8::MAX as SizeW, height: 1 } }, 1);                    
        }

        for i in 0 .. state as PosX * 2 {
            self.draw_pixel(Point { x: 2 + i, y: 2 }, 1);
        }
    }    
}

impl Surface {
    /// Reads a pixel back from the framebuffer (inverse of `draw_pixel_unsafe`). Out of range reads return 0.
    pub fn get_pixel(&self, p: Point) -> ColorType {
        if p.x < 0 || p.y < 0 || p.x as usize >= self.width as usize || p.y as usize >= self.height as usize { return 0; }
        let framebuffer = unsafe { self.framebuffer.as_ref().unwrap() };
        let pixel_i = p.y as usize * self.width as usize + p.x as usize;

        cfg_select! {
            nodem_mode = "rgb332" => {
                framebuffer.get(pixel_i).copied().unwrap_or(0)
            }
            nodem_mode = "rgb444" => {
                let byte = pixel_i * 3 / 2;
                if byte + 1 >= framebuffer.len() { return 0; }
                if pixel_i % 2 == 0 {
                    ((framebuffer[byte] as ColorType) << 4) | (framebuffer[byte + 1] >> 4) as ColorType
                } else {
                    (((framebuffer[byte] & 0x0f) as ColorType) << 8) | framebuffer[byte + 1] as ColorType
                }
            }
            any(nodem_mode = "rgb555", nodem_mode = "rgb565") => {
                let i = pixel_i * 2;
                if i + 1 >= framebuffer.len() { return 0; }
                framebuffer[i] as ColorType | (framebuffer[i + 1] as ColorType) << 8
            }
            any(nodem_mode = "rgb666", nodem_mode = "rgb24") => {
                let i = pixel_i * 3;
                if i + 2 >= framebuffer.len() { return 0; }
                framebuffer[i] as ColorType | (framebuffer[i + 1] as ColorType) << 8 | (framebuffer[i + 2] as ColorType) << 16
            }
            _ => {
                let i = pixel_i / 8;
                if i >= framebuffer.len() { return 0; }
                ((framebuffer[i] >> (7 - pixel_i % 8)) & 1) as ColorType
            }
        }
    }
}

impl Surface {
    fn draw_pixel_unsafe(&self, p: Point, color: ColorType) {        
        let framebuffer = unsafe { self.framebuffer.as_mut().unwrap() };
        let pixel_i = p.y as usize * self.width as usize + p.x as usize;

        cfg_select! {
            nodem_mode = "rgb332" => {                                            
                if pixel_i < framebuffer.len() {                                    
                    framebuffer[pixel_i] = color;            
                }
            }        
            nodem_mode = "rgb444" => {                        
                let byte = pixel_i * 3 / 2;                                
                if pixel_i % 2 == 0 {
                    framebuffer[byte + 0] = (color >> 4) as u8;
                    framebuffer[byte + 1] = (framebuffer[byte + 1] & 0x0f) | (color << 4) as u8;
                }else{
                    framebuffer[byte + 0] = (framebuffer[byte + 0] & 0xf0) | (color >> 8) as u8;
                    framebuffer[byte + 1] = (color >> 0) as u8;                        
                }                                    
            }    
            any(nodem_mode = "rgb555", nodem_mode = "rgb565") => {            
                let p_i = pixel_i * 2;                
                if pixel_i < framebuffer.len() {                                    
                    framebuffer[p_i + 0] = (color >> 0) as u8;            
                    framebuffer[p_i + 1] = (color >> 8) as u8;            
                }
            }        
            any(nodem_mode = "rgb666", nodem_mode = "rgb24") => {
                let p_i = pixel_i * 3;                
                if pixel_i + 2 < framebuffer.len() {                                    
                    framebuffer[p_i + 0] = (color >> 0) as u8;
                    framebuffer[p_i + 1] = (color >> 8) as u8;
                    framebuffer[p_i + 2] = (color >> 16) as u8;
                }
            }
            _ => {                                        
                let p_i = pixel_i / 8;                
                if p_i < framebuffer.len() {
                    let p_m = pixel_i % 8;
                    if color == 0 || (color == Color::DITHER && (p.x + p.y as PosX) % 2 == 0){                        
                        { framebuffer[p_i] &= !(1 << (7 - p_m)); }                                    
                    }else{                
                        { framebuffer[p_i] |= 1 << (7 - p_m); }                
                    }
                }
            } 
        }
        
        #[cfg(feature = "stencil")] {
            let s_i = Self::pixel_buffer_size(self.width, self.height) + (pixel_i / 8);
            if s_i < framebuffer.len() {
                framebuffer[s_i] |= 1 << (7 - (pixel_i % 8))
            }
        }
    }
}