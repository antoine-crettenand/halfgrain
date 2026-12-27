use crate::files::Result;
use moxcms::{ColorProfile, DataColorSpace, Layout};

pub(crate) fn convert_input(img: &mut image::Rgba32FImage, bytes: &[u8]) -> Result<()> {
    let profile = ColorProfile::new_from_slice(bytes)?;
    let layout = match profile.color_space {
        DataColorSpace::Rgb => Layout::Rgb,
        DataColorSpace::Gray => Layout::Gray,
        _ => {
            return Err(
                "Unsupported embedded colour space. Convert the source to RGB before opening."
                    .into(),
            );
        }
    };
    let t = profile.create_transform_f32(
        layout,
        &ColorProfile::new_srgb(),
        Layout::Rgb,
        Default::default(),
    )?;
    for block in img.as_mut().chunks_mut(4096 * 4) {
        let input: Vec<_> = block
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|v| v[..layout.channels()].iter().copied())
            .collect();
        let mut output = vec![0.; block.len() / 4 * 3];
        t.transform(&input, &mut output)?;
        for (rgba, rgb) in block
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(output.as_chunks::<3>().0.iter())
        {
            rgba[..3].copy_from_slice(rgb);
        }
    }
    Ok(())
}
