//! On its own, as overflowing the stack takes the whole test binary down.
#![cfg(feature = "embedded-graphics")]

use st77916::Framebuffer;

#[test]
fn heap_framebuffer_does_not_pass_through_the_stack() {
    const FB: usize = 4 * 1024 * 1024;
    let len = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            let fb = Framebuffer::heap::<FB>();
            assert!(fb.iter().all(|&b| b == 0));
            fb.len()
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(len, FB);
}
