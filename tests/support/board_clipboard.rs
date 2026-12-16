// Independent X11 clipboard receiver; run with the original image as its only argument.
fn main() {
    let path = std::env::args_os().nth(1).expect("original image path");
    let expected = image::open(path).expect("decode original").to_rgba8();
    let mut clipboard = arboard::Clipboard::new().expect("open system clipboard");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if let Ok(got) = clipboard.get_image()
            && (got.width, got.height) == (expected.width() as usize, expected.height() as usize)
            && got.bytes.as_ref() == expected.as_raw()
        {
            println!("Clipboard matches {} × {} RGBA", got.width, got.height);
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "clipboard pixels or dimensions did not match original"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
