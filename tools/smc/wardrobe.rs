//! Headless, offline wardrobe portrait. Only rendered pixels are sent to the portal.
use crate::{
    archives::{Archives, NAMES},
    avatar::{self, Look},
};
use anyhow::{Context, Result, ensure};
use bevy::{mesh::VertexAttributeValues as A, prelude::*};
use std::path::PathBuf;
const W: usize = 240;
const H: usize = 310;
const FRAMES: usize = 16;

pub fn render() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().context("pack dir")?);
    let dest = args.next().context("output")?;
    let look = Look {
        model: args.next().context("model")?.parse()?,
        scale: args.next().context("scale")?.parse()?,
        heading: 0,
        items: args
            .map(|s| -> Result<_> {
                let (slot, id) = s.split_once(':').context("gear")?;
                Ok((slot.parse()?, id.parse()?))
            })
            .collect::<Result<Vec<_>>>()?,
    };
    let packs = Archives::from_paths(&NAMES.map(|n| dir.join(format!("{n}.pk2"))))?;
    let a = avatar::load(&packs, &look).context("model")?;
    let idx = a.clips.iter().position(|x| x.name == "Idle").unwrap_or(0);
    let clip = a.clips.get(idx).context("no idle")?;
    ensure!(clip.duration > 0.);
    let mut output = image::RgbaImage::new((W * FRAMES) as u32, H as u32);
    let mut origin = Vec3::ZERO;
    let mut scale = 1.;
    for frame in 0..FRAMES {
        let phase = frame as f32 / FRAMES as f32;
        let yaw = -0.24 + 0.18 * (std::f32::consts::TAU * phase).sin();
        let pose = a.pose(
            idx,
            clip.duration * phase,
            Mat4::from_rotation_x(0.055) * Mat4::from_rotation_y(yaw),
        );
        let bones = pose.iter().zip(&a.inverse).map(|(m, b)| *m * *b).collect::<Vec<_>>();
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        let mut buffers = vec![];
        for (mesh, tex) in &a.parts {
            let (
                Some(A::Float32x3(ps)),
                Some(A::Float32x3(ns)),
                Some(A::Float32x2(uv)),
                Some(A::Uint16x4(js)),
                Some(A::Float32x4(ws)),
            ) = (
                mesh.attribute(Mesh::ATTRIBUTE_POSITION),
                mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
                mesh.attribute(Mesh::ATTRIBUTE_UV_0),
                mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX),
                mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT),
            )
            else {
                continue;
            };
            let mut v = Vec::with_capacity(ps.len());
            for i in 0..ps.len() {
                let mut m = Mat4::ZERO;
                for k in 0..4 {
                    if ws[i][k] > 0. {
                        m += bones[js[i][k] as usize] * ws[i][k]
                    }
                }
                let p = m.transform_point3(ps[i].into());
                let n = m.transform_vector3(ns[i].into()).normalize_or_zero();
                let light = 0.74 + 0.54 * n.dot(Vec3::new(-0.45, 0.55, 0.7)).max(0.) + 0.3 * (1. - n.z.abs()).powi(3);
                v.push((p, Vec2::from(uv[i]), light));
                lo = lo.min(p);
                hi = hi.max(p);
            }
            buffers.push((
                v,
                mesh.indices().context("triangles")?.iter().collect::<Vec<_>>(),
                &a.images[*tex],
            ));
        }
        if frame == 0 {
            ensure!((hi - lo).y > 0.01);
            scale = (H as f32 / (hi - lo).y).min(W as f32 / (hi - lo).x) * 0.9;
            origin = (hi + lo) * 0.5;
        }
        let mut depth = vec![f32::NEG_INFINITY; W * H];
        for (mut v, indices, (img, cutout)) in buffers {
            let data = img.data.as_ref().context("texture")?;
            for (p, _, _) in &mut v {
                *p = (*p - origin) * Vec3::new(scale, -scale, scale) + Vec3::new(W as f32 / 2., H as f32 / 2., 0.);
            }
            for tri in indices.chunks_exact(3) {
                let [(a, s, l), (b, t, m), (c, u, n)] = [v[tri[0]], v[tri[1]], v[tri[2]]];
                let q = a.min(b).min(c).floor().max(Vec3::ZERO);
                let r = a.max(b).max(c).ceil().min(Vec3::new(W as f32, H as f32, f32::MAX));
                let ab = (b - a).truncate();
                let ac = (c - a).truncate();
                let area = ab.perp_dot(ac);
                if area.abs() < 0.001 {
                    continue;
                }
                for y in q.y as usize..r.y as usize {
                    for x in q.x as usize..r.x as usize {
                        let d = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a.truncate();
                        let j = d.perp_dot(ac) / area;
                        let k = ab.perp_dot(d) / area;
                        let i = 1. - j - k;
                        if i.min(j).min(k) < -0.0001 {
                            continue;
                        }
                        let z = i * a.z + j * b.z + k * c.z;
                        if z <= depth[y * W + x] {
                            continue;
                        }
                        let uv = i * s + j * t + k * u;
                        let width = img.width() as usize;
                        let height = img.height() as usize;
                        let at = 4
                            * ((uv.y.rem_euclid(1.) * height as f32) as usize % height * width
                                + (uv.x.rem_euclid(1.) * width as f32) as usize % width);
                        if *cutout && data[at + 3] < 100 {
                            continue;
                        }
                        depth[y * W + x] = z;
                        let light = i * l + j * m + k * n;
                        let color = |ch: usize| (data[at + ch] as f32 * light) as u8;
                        output.put_pixel(
                            (x + frame * W) as u32,
                            y as u32,
                            image::Rgba([color(0), color(1), color(2), 255]),
                        );
                    }
                }
            }
        }
    }
    output.save(dest)?;
    Ok(())
}
