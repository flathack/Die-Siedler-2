use s2_formats::{MAX_BLOCK_BYTES, iff::decode_iff_lbm, inspect};
fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = name.to_vec();
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
    out
}
fn image(body: &[u8]) -> Vec<u8> {
    let mut form = b"ILBM".to_vec();
    let mut header = [0; 20];
    header[..11].copy_from_slice(&[0, 2, 0, 1, 0, 0, 0, 0, 1, 1, 1]);
    form.extend(chunk(b"BMHD", &header));
    form.extend(chunk(b"CMAP", &[1, 2, 3, 4, 5, 6]));
    form.extend(chunk(b"CRNG", &[0, 0, 0, 9, 0, 3, 0, 1]));
    form.extend(chunk(b"BODY", body));
    chunk(b"FORM", &form)
}
#[test]
fn planar_mask_and_cycle() {
    let raw = image(&[1, 128, 0, 1, 128, 0]);
    let img = decode_iff_lbm(&raw, Default::default()).unwrap();
    assert_eq!(img.rgba, [4, 5, 6, 255, 1, 2, 3, 0]);
    assert_eq!(img.info.cycles[0].rate, 9);
    assert_eq!(img.info.cycles[0].flags, 3);
    for n in 0..raw.len() {
        assert!(inspect(&raw[..n], false).is_err());
    }
}
#[test]
fn rejects_broken_runs_and_size_overflow() {
    for body in [&[251, 0][..], &[128], &[3, 0], &[255]] {
        assert!(inspect(&image(body), false).is_err());
    }
    assert!(inspect(&vec![0; MAX_BLOCK_BYTES + 1], true).is_err());
}
#[test]
fn cp437_and_nul() {
    assert_eq!(s2_formats::decode_cp437(&[129, 0, 1]), "ü");
}
