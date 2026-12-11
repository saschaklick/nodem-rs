cfg_select! {
    feature = "ui" => {
        #[path = "../../impl/sdl2.rs"]
        mod sdl2;
        use sdl2::Example;
        #[cfg(feature = "vm")]
        use sdl2::time::StdTime;
    }
    _ => {
        #[path = "../../impl/term.rs"]        
        mod term;
        use term::Example;
        #[cfg(feature = "vm")]
        use term::time::StdTime;
    }
}

use nodem_rs::*;
use nodem_rs::surface::*;
use nodem_rs::runtime::{ Env, Runtime };
    
pub static PKG_INT: &'static [u8] = include_bytes!("../../pkg/int.pkg");

// The platform owns the framebuffer (and its Surface); the runtime brings its own Surface. Each frame
// the platform's surface is swapped into the runtime, run, and swapped back, so the platform keeps
// drawing from the buffer it already presents.
static mut ENV: Option<Env<'static>> = None;

#[allow(static_mut_refs)]
fn env() -> &'static mut Env<'static> {
    unsafe { ENV.as_mut().expect("init not called") }
}

impl Example {
    #[allow(static_mut_refs)]
    pub fn init(self: &mut Self, surface: &mut Surface) {
        // No buffer of its own: the real surface is swapped in before every run.
        let mut env = Env::new(&mut [], surface.width, surface.height);
        env.status_message = None;
        #[cfg(feature = "vm")]
        env.set_vm_interrupt(virtmach::interrupts::time::INDEX as usize, Box::new(StdTime::new()));
        unsafe { ENV = Some(env); }

        // Package 0 (sys) is loaded by the runtime itself, 1 is the application's.
        surface.media.load_pkg(PKG_INT.as_ptr(), PKG_INT.len(), 1);
    }

    pub fn repeat(self: &mut Self, surface: &mut Surface, _repeat_cnt: u32, _cursor: Point, _action: u8) {
        let env = env();
        core::mem::swap(&mut env.surface, surface);
        env.run();
        core::mem::swap(&mut env.surface, surface);
    }
}

#[tokio::main]
async fn main(){    
    Example::main().await;
}