#[cfg(test)]
extern crate std;
use std::{string::String, vec, vec::Vec};

use crate::{control::{Control, ControlMode, IControl, LoaderRet}, surface::Surface};
use crate::tests::helpers::PKG_SYS;
use crate::tests::pkg_load::package;

/// The loader keeps its package buffer in a process-wide static, so these tests must not overlap.
static LOADER: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOADER.lock().unwrap_or_else(|e| e.into_inner())
}

fn send(control: &mut Control, surface: &mut Surface, buf: &[u8]) -> String {
    let mut listeners: [Option<&mut dyn IControl>; 4] = [None, None, None, None];
    let mut res = String::new();
    let _ = control.process(buf, surface, &mut listeners, &mut res);
    res
}

fn header(len: usize) -> Vec<u8> {
    let mut buf = b"pkg\n".to_vec();
    buf.extend_from_slice(&(len as u32).to_le_bytes());
    buf
}

#[test]
fn control_split_header_progress_no_panic() {
    let _guard = lock();
    let mut fb = vec![0u8; 8 * 8 / 8];
    let mut surface = Surface::new(fb.as_mut_slice(), 8, 8);
    let mut control = Control::default();
    send(&mut control, &mut surface, b"pkg\n");
    // 1024 bytes: the first header byte is 0x00, so the partial size is 0.
    send(&mut control, &mut surface, &[0x00]);
    assert!(control.is_loader_busy());
    assert_eq!(control.get_loader_progress(255), None);
    send(&mut control, &mut surface, &[0x04, 0x00, 0x00]);
    assert_eq!(control.get_loader_progress(255), Some(0));
}

#[test]
fn control_empty_package_rejected_rest_is_commands() {
    let _guard = lock();
    let mut fb = vec![0u8; 8 * 8 / 8];
    let mut surface = Surface::new(fb.as_mut_slice(), 8, 8);
    let mut control = Control::default();
    let mut buf = header(0);
    buf.extend_from_slice(b"info\n");
    let res = send(&mut control, &mut surface, &buf);
    assert!(res.starts_with("pkg3\r\n"), "{res}");
    assert!(res.contains(env!("CARGO_PKG_NAME")), "{res}");
    assert!(matches!(control.mode, ControlMode::LineMode));
    assert!(matches!(control.get_loader_error(), LoaderRet::NotEnoughSpace));
    assert_eq!(control.get_loader_progress(255), None);
}

#[test]
fn control_package_then_command_in_one_buffer() {
    let _guard = lock();
    let mut fb = vec![0u8; 8 * 8 / 8];
    let mut surface = Surface::new(fb.as_mut_slice(), 8, 8);
    let mut control = Control::default();
    let mut buf = header(PKG_SYS.len());
    buf.extend_from_slice(PKG_SYS);
    buf.extend_from_slice(b"info\n");
    let res = send(&mut control, &mut surface, &buf);
    assert!(res.contains("pkg0\r\n"), "{res}");
    assert!(res.contains(env!("CARGO_PKG_NAME")), "{res}");
    assert!(!control.is_loader_busy());
}

#[test]
fn control_new_pkg_clears_previous_error() {
    let _guard = lock();
    let mut fb = vec![0u8; 8 * 8 / 8];
    let mut surface = Surface::new(fb.as_mut_slice(), 8, 8);
    let mut control = Control::default();

    // Rejected (empty) and failed (corrupt) transfers leave their error behind: the loader stays "busy".
    let res = send(&mut control, &mut surface, &header(0));
    assert!(res.contains("pkg3\r\n"), "{res}");
    assert!(control.is_loader_busy());
    let mut buf = header(16);
    buf.extend_from_slice(&[0u8; 16]);
    let res = send(&mut control, &mut surface, &buf);
    assert!(res.contains("pkg4\r\n"), "{res}");
    assert!(control.is_loader_busy());

    // A new transfer starts clean.
    send(&mut control, &mut surface, b"pkg\n");
    assert!(matches!(control.get_loader_error(), LoaderRet::Ok));
    assert!(!control.is_loader_busy());
    let mut buf = (PKG_SYS.len() as u32).to_le_bytes().to_vec();
    buf.extend_from_slice(PKG_SYS);
    let res = send(&mut control, &mut surface, &buf);
    assert!(res.contains("pkg0\r\n"), "{res}");
    assert!(!control.is_loader_busy());
}

#[test]
fn control_smaller_package_after_larger_one() {
    let _guard = lock();
    let mut fb = vec![0u8; 8 * 8 / 8];
    let mut surface = Surface::new(fb.as_mut_slice(), 8, 8);
    let mut control = Control::default();

    let mut buf = header(PKG_SYS.len());
    buf.extend_from_slice(PKG_SYS);
    assert!(send(&mut control, &mut surface, &buf).contains("pkg0\r\n"));

    // The bytes the larger package left behind in the buffer must not count towards the CRC.
    let small = package(&[crate::media::LIBMAGIC_IMAGE, 1, 0, 0xff, crate::media::LIBMAGIC_EOL]);
    let mut buf = header(small.len());
    buf.extend_from_slice(&small);
    let res = send(&mut control, &mut surface, &buf);
    assert!(res.contains("pkg0\r\n"), "{res}");
}

#[test]
#[cfg(not(any(nodem_mode = "rgb332", nodem_mode = "rgb444", nodem_mode = "rgb555", nodem_mode = "rgb565", nodem_mode = "rgb666", nodem_mode = "rgb24")))]
fn control_pbm_dump() {
    let mut fb = vec![0u8; 8 * 3 / 8 + 1];
    let mut surface = Surface::new(fb.as_mut_slice(), 8, 3);
    surface.clear(0);
    surface.draw_pixel(crate::Point { x: 0, y: 0 }, 1);
    surface.draw_pixel(crate::Point { x: 7, y: 2 }, 1);
    let mut control = Control::default();
    let out = send(&mut control, &mut surface, b"@pbm\n");
    assert_eq!(out, "P1\r\n8 3\r\n01111111\r\n11111111\r\n11111110\r\n@0\r\n");
}

#[test]
#[cfg(nodem_mode = "rgb24")]
fn control_ppm_dump() {
    let mut fb = vec![0u8; 2 * 1 * 3];
    let mut surface = Surface::new(fb.as_mut_slice(), 2, 1);
    surface.clear(0);
    surface.draw_pixel(crate::Point { x: 1, y: 0 }, crate::Color::from_rgb(255, 10, 0));
    let mut control = Control::default();
    let out = send(&mut control, &mut surface, b"@pbm\n");
    assert_eq!(out, "P3\r\n2 1\r\n255\r\n0 0 0 255 10 0\r\n@0\r\n");
}

#[test]
#[cfg(not(any(nodem_mode = "rgb332", nodem_mode = "rgb444", nodem_mode = "rgb555", nodem_mode = "rgb565", nodem_mode = "rgb666", nodem_mode = "rgb24")))]
fn control_pbm_reduce() {
    let mut fb = vec![0u8; 8 * 3 / 8 + 1];
    let mut surface = Surface::new(fb.as_mut_slice(), 5, 3);
    surface.clear(0);
    surface.fill_rect(crate::Area { point: crate::Point { x: 0, y: 0 }, size: crate::Size { width: 2, height: 2 } }, 1);
    let mut control = Control::default();
    // 5x3 at 1/2 -> 3x2: a bright block, then two dark blocks; edge blocks are averaged over existing pixels.
    assert_eq!(send(&mut control, &mut surface, b"@pbm,0,2\n"), "P1\r\n3 2\r\n011\r\n111\r\n@0\r\n");
    assert_eq!(send(&mut control, &mut surface, b"@pbm,0,1\n"), send(&mut control, &mut surface, b"@pbm\n"));
}
