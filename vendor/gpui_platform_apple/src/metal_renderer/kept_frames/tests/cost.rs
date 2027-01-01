//! What a frame of the app costs, whole and in parts. Run it in release.
use super::*;

const WIDTH: f32 = 2560.;
const HEIGHT: f32 = 1700.;
/// Where a scene moves.
const PICTURE: Bounds<ScaledPixels> = Bounds {
    origin: Point::new(ScaledPixels(560.), ScaledPixels(0.)),
    size: Size {
        width: ScaledPixels(2000.),
        height: ScaledPixels(1700.),
    },
};

fn glyph(renderer: &MetalRenderer, index: usize) -> AtlasTile {
    let dims = target(20, 30);
    renderer
        .sprite_atlas
        .get_or_insert_with(
            AtlasKey::Svg(RenderSvgParams {
                path: format!("glyph {index}").into(),
                size: dims,
            }),
            &mut || {
                let mut bytes = vec![0u8; 600];
                for y in 4..26usize {
                    for x in 2..18usize {
                        if x / 3 % 3 == index % 3 || y / 3 % 4 == index % 4 {
                            bytes[y * 20 + x] = [255, 255, 120][(x + y + index) % 3];
                        }
                    }
                }
                Ok(Some((dims, Cow::Owned(bytes))))
            },
        )
        .unwrap()
        .unwrap()
}

#[derive(Clone, Copy)]
struct App {
    alpha: f32,
    scrolled: usize,
    last_line: usize,
    typed: usize,
    moved: usize,
}

impl App {
    fn scene(&self, renderer: &MetalRenderer, scene: &mut Scene) {
        self.scene_over(renderer, scene, |_| {});
    }

    /// The same over what is painted right above the window's background.
    fn scene_over(
        &self,
        renderer: &MetalRenderer,
        scene: &mut Scene,
        behind: impl FnOnce(&mut Scene),
    ) {
        scene.clear();
        let full = area(0., 0., WIDTH, HEIGHT);
        let mut quad = |bounds, lightness, alpha, radius: f32, border: f32| {
            scene.insert_primitive(Quad {
                bounds,
                content_mask: ContentMask { bounds: full },
                background: hsla(0., 0., lightness, alpha).into(),
                border_color: hsla(0., 0., 0.3, 1.),
                corner_radii: Corners::all(ScaledPixels(radius)),
                border_widths: Edges::all(ScaledPixels(border)),
                ..Default::default()
            })
        };
        if self.alpha < 1. {
            // The window's material shows through both.
            quad(area(0., 0., 560., 1700.), 0.05, 0.6, 0., 0.);
            quad(area(560., 0., 2000., 1700.), 0.104, 0.75, 0., 0.);
        } else {
            quad(full, 0.104, 1., 0., 0.);
            quad(area(0., 0., 560., 1700.), 0.05, 1., 0., 0.);
            quad(area(560., 0., 2000., 1700.), 0.104, 1., 0., 0.);
        }
        quad(area(16., 432., 528., 64.), 0.15, 1., 16., 0.);
        quad(area(16., 1532., 528., 72.), 0.12, 1., 16., 0.);
        quad(area(576., 8., 448., 56.), 0.18, 1., 16., 0.);
        quad(area(584., 1446., 992., 228.), 0.17, 1., 48., 2.);
        behind(scene);
        let conversation = area(560., 68., 1040., 1370.);
        let mut line = |x: f32, y: f32, count: usize, text: usize, mask| {
            for index in (0..count).filter(|index| index % 6 != 5) {
                let bounds = area(x + index as f32 * 15.5, y, 20., 30.);
                scene.insert_primitive(MonochromeSprite {
                    order: 0,
                    animation: Default::default(),
                    tile: glyph(renderer, (index * 7 + text * 5) % 61),
                    bounds,
                    content_mask: ContentMask { bounds: mask },
                    color: hsla(0., 0., 0.93, 1.),
                    transformation: TransformationMatrix::unit(),
                });
            }
        };
        for row in 0..27 {
            line(
                656.,
                70. + row as f32 * 48.,
                58,
                row + self.scrolled,
                conversation,
            );
        }
        line(
            656.,
            70. + 27. * 48.,
            self.last_line,
            27 + self.scrolled,
            conversation,
        );
        for row in 0..16 {
            line(76., 30. + row as f32 * 64., 22, row, full);
        }
        line(620., 1500., self.typed, 3, full);
        line(640., 1610., 50, 4, full);
        for row in 0..4 {
            line(1640., 30. + row as f32 * 64., 30, row, full);
        }
        // A picture over the whole window, as in a new session.
        if self.moved > 0 {
            for row in 0..56 {
                line(4., row as f32 * 30., 160, row + self.moved, full);
            }
        }
        scene.finish();
    }
}

/// The thread's time, or that of the whole process.
fn cpu(clock: u32) -> f64 {
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock: u32) -> u64;
    }
    unsafe { clock_gettime_nsec_np(clock) as f64 / 1e3 }
}

/// What the process is charged for, in MiB.
fn footprint() -> f64 {
    let mut usage = unsafe { mem::zeroed::<libc::rusage_info_v4>() };
    let status = unsafe {
        libc::proc_pid_rusage(
            std::process::id() as i32,
            libc::RUSAGE_INFO_V4,
            ptr::from_mut(&mut usage).cast(),
        )
    };
    assert_eq!(status, 0);
    usage.ri_phys_footprint as f64 / 1024. / 1024.
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

#[test]
#[ignore = "a measurement"]
fn cost() {
    let pause = Duration::from_millis(60);
    for (name, alpha) in [("opaque", 1f32), ("translucent", 0.9)] {
        for (mix, kinds) in [
            ("one line", &[0][..]),
            ("scroll", &[1]),
            ("typing", &[2]),
            ("3 lines, 1 scroll", &[0, 0, 0, 1]),
            ("moving picture", &[3]),
        ] {
            let mut whole = renderer(alpha == 1.);
            whole.kept = None;
            let whole_layer = whole.layer.clone().unwrap();
            whole_layer.setDrawableSize(CGSize::new(WIDTH as f64, HEIGHT as f64));
            let mut kept = renderer(alpha == 1.);
            let mut app = App {
                alpha,
                scrolled: 0,
                last_line: 6,
                typed: 3,
                moved: 0,
            };
            let [mut whole_gpu, mut kept_gpu, mut whole_cpu, mut kept_cpu] =
                [const { Vec::new() }; 4];
            let mut scene = Scene::default();
            for frame in 0..68 {
                match kinds[frame % kinds.len()] {
                    0 => {
                        app.last_line = if app.last_line > 50 {
                            6
                        } else {
                            app.last_line + 2
                        }
                    }
                    1 => app.scrolled += 1,
                    3 => app.moved += 1,
                    _ => app.typed = app.typed % 40 + 1,
                }
                let time = |command_buffer: &ProtocolObject<dyn MTLCommandBuffer>| {
                    command_buffer.commit();
                    command_buffer.waitUntilCompleted();
                    assert_eq!(command_buffer.status(), MTLCommandBufferStatus::Completed);
                    (command_buffer.GPUEndTime() - command_buffer.GPUStartTime()) * 1e3
                };
                objc2::rc::autoreleasepool(|_| {
                    app.scene(&whole, &mut scene);
                    let drawable = whole_layer.nextDrawable().unwrap();
                    let texture = drawable.texture();
                    let start = cpu(16);
                    let command_buffer = whole
                        .render_frame(&scene, &texture, target(2560, 1700), None)
                        .unwrap();
                    whole_cpu.push(cpu(16) - start);
                    whole_gpu.push(time(&command_buffer));
                });
                std::thread::sleep(pause);
                objc2::rc::autoreleasepool(|_| {
                    app.scene(&kept, &mut scene);
                    let start = cpu(16);
                    let drawn = kept.render_kept(&scene, target(2560, 1700), 1.).unwrap();
                    kept_cpu.push(cpu(16) - start);
                    // A space changes nothing.
                    let Some((index, command_buffer)) = drawn else {
                        return kept_gpu.push(0.);
                    };
                    kept_gpu.push(time(&command_buffer));
                    let _ = index;
                });
                std::thread::sleep(pause);
            }
            // What it takes to find the changes, for the next frames of this kind.
            let mut changes = SceneChanges::default();
            changes.follow(&scene, target(2560, 1700), 0, true);
            let mut finding = Vec::new();
            for frame in 0..40 {
                match kinds[frame % kinds.len()] {
                    0 => app.last_line = app.last_line % 50 + 2,
                    1 => app.scrolled += 1,
                    3 => app.moved += 1,
                    _ => app.typed = app.typed % 40 + 1,
                }
                app.scene(&whole, &mut scene);
                let start = cpu(16);
                changes.follow(&scene, target(2560, 1700), 0, true);
                finding.push(cpu(16) - start);
                std::thread::sleep(Duration::from_millis(20));
            }
            print!("finding {:.0} us  ", finding.iter().sum::<f64>() / 40.);
            let mean = |values: &[f64]| values[8..].iter().sum::<f64>() / (values.len() - 8) as f64;
            println!(
                "{name:12} {mix:18} GPU ms whole {:.3} kept {:.3} ({:+.0} %)  encoding CPU us whole {:.0} kept {:.0}  surfaces {}",
                mean(&whole_gpu),
                mean(&kept_gpu),
                (mean(&kept_gpu) / mean(&whole_gpu) - 1.) * 100.,
                median(whole_cpu),
                median(kept_cpu),
                kept.kept.as_ref().unwrap().surfaces.len(),
            );
        }
    }
}

/// `draw` as a window calls it, for a layer that is in none. It presents, but
/// nothing composites it.
#[test]
#[ignore = "a measurement"]
fn cost_of_presenting() {
    for round in 0..2 {
        for keep in [false, true] {
            let mut renderer = renderer(true);
            if !keep {
                renderer.kept = None;
            }
            renderer.update_drawable_size(target(2560, 1700));
            let mut app = App {
                alpha: 1.,
                scrolled: 0,
                last_line: 6,
                typed: 3,
                moved: 0,
            };
            let mut scene = Scene::default();
            let empty = footprint();
            let [mut thread, mut process, mut wall] = [const { Vec::new() }; 3];
            for frame in 0..90 {
                if frame % 4 == 3 {
                    app.scrolled += 1;
                } else {
                    app.last_line = if app.last_line > 50 {
                        6
                    } else {
                        app.last_line + 2
                    };
                }
                app.scene(&renderer, &mut scene);
                let start = (cpu(16), cpu(12), Instant::now());
                objc2::rc::autoreleasepool(|_| renderer.draw(&scene));
                wall.push(start.2.elapsed().as_secs_f64() * 1e6);
                flush();
                if let Some(kept) = &renderer.kept
                    && kept.shown.as_ref().unwrap().lock().is_waiting()
                {
                    renderer.run_loop();
                }
                thread.push(cpu(16) - start.0);
                std::thread::sleep(Duration::from_millis(50));
                process.push(cpu(12) - start.1);
            }
            println!(
                "round {round}, {}: a frame takes {:.0} us of the thread, {:.0} us of the process, {:.0} us of time; {:.1} MiB in {} surfaces",
                if keep { "kept" } else { "whole" },
                median(thread),
                median(process),
                median(wall),
                footprint() - empty,
                renderer.kept.as_ref().map_or(0, |kept| kept.surfaces.len()),
            );
        }
    }
}

/// The glyphs of a scene at one moment: thousands on a grid, of which those of a
/// few figures differ from the moment before. As many as the app's scenes have.
fn scene_glyphs(renderer: &MetalRenderer, moment: usize) -> Vec<(u32, MonochromeSprite)> {
    let glyphs: Vec<_> = (0..8).map(|index| glyph(renderer, index)).collect();
    let figures = (0..8).map(|figure| {
        let turn = moment as f32 * 0.05 + figure as f32 * 0.8;
        let (x, y) = (turn.cos(), (turn * 1.3).sin());
        (1560. + 800. * x, 850. + 700. * y)
    });
    let figures: Vec<_> = figures.collect();
    let mut cells = Vec::new();
    for row in 0..113 {
        for column in 0..285 {
            let (x, y) = (563. + 7. * column as f32, 2. + 15. * row as f32);
            let near = figures
                .iter()
                .map(|(left, top)| (x - left).hypot(y - top))
                .fold(f32::MAX, f32::min);
            let tile = if near < 130. {
                glyphs[2 + near as usize / 22]
            } else if (row * 31 + column * 17) % 7 == 0 {
                glyphs[(row + column) % 2]
            } else {
                continue;
            };
            let sprite = MonochromeSprite {
                order: 0,
                animation: Default::default(),
                tile,
                bounds: area(x, y, 7., 12.),
                content_mask: ContentMask { bounds: PICTURE },
                color: hsla(0., 0., 0.9, 0.3),
                transformation: TransformationMatrix::unit(),
            };
            cells.push(((row * 285 + column) as u32, sprite));
        }
    }
    cells
}

/// What differs from one moment to the next.
fn steps(
    from: &[(u32, MonochromeSprite)],
    to: &[(u32, MonochromeSprite)],
) -> Vec<(u32, Option<MonochromeSprite>)> {
    let (old, new) = (
        from.iter().copied().collect::<BTreeMap<_, _>>(),
        to.iter().copied().collect::<BTreeMap<_, _>>(),
    );
    (0..113 * 285)
        .filter(|cell| old.get(cell).map(|at| at.tile) != new.get(cell).map(|at| at.tile))
        .map(|cell| (cell, new.get(&cell).copied()))
        .collect()
}

fn instructions() -> f64 {
    // SAFETY: The call fills the structure for this process.
    let mut usage = unsafe { mem::zeroed::<libc::rusage_info_v4>() };
    unsafe {
        let usage = ptr::from_mut(&mut usage).cast();
        libc::proc_pid_rusage(std::process::id() as i32, libc::RUSAGE_INFO_V4, usage);
    }
    usage.ri_instructions as f64 / 1e6
}

/// A scene that moves behind a conversation, a reply that grows a line, and both.
#[test]
#[ignore = "a measurement"]
fn cost_of_a_moving_scene() {
    let size = target(2560, 1700);
    for alpha in [0.6, 1.] {
        let mut renderer = renderer(alpha == 1.);
        for (what, moves, grows) in [
            ("scene", true, false),
            ("line", false, true),
            ("scene and line", true, true),
        ] {
            let mut results = Vec::new();
            for keeps in [false, true] {
                let mut app = App {
                    alpha,
                    scrolled: 0,
                    last_line: 6,
                    typed: 3,
                    moved: 0,
                };
                let [mut gpu, mut changing, mut drawing] = [const { Vec::new() }; 3];
                let mut cells = scene_glyphs(&renderer, 0);
                let mut scene = Scene::default();
                let mut spare = Scene::default();
                let mut layer = None;
                app.scene_over(&renderer, &mut scene, |scene| {
                    layer = Some(scene.paint_cells(PICTURE, cells.iter().copied()));
                });
                let layer = layer.unwrap();
                for frame in 0..40 {
                    if grows {
                        // Every sixth place is a space.
                        app.last_line += 1 + usize::from(app.last_line % 6 == 5);
                        let mut next = Scene::default();
                        app.scene_over(&renderer, &mut next, |next| {
                            next.replay_cells(&layer, &scene)
                        });
                        scene = next;
                    }
                    if moves && (!grows || frame % 2 == 0) {
                        let next = scene_glyphs(&renderer, frame + 1);
                        let steps = steps(&cells, &next);
                        cells = next;
                        let before = instructions();
                        assert!(scene.change_cells(&layer, &mut spare, steps));
                        changing.push(instructions() - before);
                    }
                    if !keeps {
                        let kept = renderer.kept.as_mut().unwrap();
                        kept.forget();
                        kept.pace = Pace::default();
                    }
                    let before = instructions();
                    objc2::rc::autoreleasepool(|_| {
                        let Some((_, work)) = renderer.render_kept(&scene, size, 1.).unwrap()
                        else {
                            return;
                        };
                        drawing.push(instructions() - before);
                        work.commit();
                        work.waitUntilCompleted();
                        gpu.push((work.GPUEndTime() - work.GPUStartTime()) * 1e3);
                    });
                    // The pace of a scene, so that the GPU is as slow as it is then.
                    std::thread::sleep(Duration::from_millis(60));
                }
                changing.push(0.);
                results.push((median(gpu), median(changing), median(drawing)));
            }
            println!(
                "{} {what:14} GPU ms whole {:.3} kept {:.3}. M instructions to change cells {:.2}, to draw whole {:.2} kept {:.2}",
                if alpha < 1. {
                    "translucent"
                } else {
                    "opaque     "
                },
                results[0].0,
                results[1].0,
                results[1].1,
                results[0].2,
                results[1].2,
            );
        }
    }
}

/// What the steps on the way to a kept frame take, for a scene that moves and for
/// a line that grows.
#[test]
#[ignore = "a measurement"]
fn cost_of_cutting() {
    let size = target(2560, 1700);
    let renderer = renderer(false);
    let mut app = App {
        alpha: 0.6,
        scrolled: 0,
        last_line: 6,
        typed: 3,
        moved: 0,
    };
    let (mut scene, mut spare) = (Scene::default(), Scene::default());
    let mut cells = scene_glyphs(&renderer, 0);
    let mut layer = None;
    app.scene_over(&renderer, &mut scene, |scene| {
        layer = Some(scene.paint_cells(PICTURE, cells.iter().copied()));
    });
    let layer = layer.unwrap();
    let (mut changes, mut part) = (SceneChanges::default(), ScenePart::default());
    for (what, moves, grows) in [
        ("nothing", false, false),
        ("scene", true, false),
        ("line", false, true),
    ] {
        let mut counted = [const { Vec::new() }; 5];
        for frame in 0..40 {
            if grows {
                app.last_line += 1 + usize::from(app.last_line % 6 == 5);
                spare.clear();
                let replaying = Cell::new(0.);
                app.scene_over(&renderer, &mut spare, |next| {
                    let before = instructions();
                    next.replay_cells(&layer, &scene);
                    replaying.set(instructions() - before);
                });
                counted[0].push(replaying.get());
                mem::swap(&mut scene, &mut spare);
                spare.clear();
            }
            if moves {
                let next = scene_glyphs(&renderer, frame + 1);
                let steps = steps(&cells, &next);
                counted[1].push(steps.len() as f64);
                cells = next;
                let before = instructions();
                assert!(scene.change_cells(&layer, &mut spare, steps));
                counted[2].push(instructions() - before);
            }
            let before = instructions();
            changes.follow(&scene, size, 0, true);
            counted[3].push(instructions() - before);
            let last = changes.frame() - 1;
            let before = instructions();
            part.cut(&scene, &changes, last, [0; 4]);
            counted[4].push(instructions() - before);
        }
        let [replay, steps, change, follow, cut] = counted.map(|mut counted| {
            counted.push(0.);
            median(counted)
        });
        println!(
            "{what:8} replay {replay:.3}, change {change:.3} in {steps} cells, follow {follow:.3}, cut {cut:.3} M instructions; {} sprites in {} areas",
            part.scene.monochrome_sprites.len(),
            part.areas.len(),
        );
    }
}

/// How long a kept frame takes the GPU at the pace of a scene, by the time from
/// its start to its end and by what the system charges the process for. `GPU_OF`
/// names a program that prints the latter for a process.
#[test]
#[ignore = "a measurement"]
fn cost_at_the_pace_of_a_scene() {
    let charged = || -> f64 {
        let Ok(program) = std::env::var("GPU_OF") else {
            return 0.;
        };
        let id = std::process::id().to_string();
        let output = std::process::Command::new(program).arg(id).output();
        String::from_utf8(output.unwrap().stdout)
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    };
    let size = target(2560, 1700);
    for pause in [5, 60, 125] {
        for what in ["whole", "kept", "empty pass", "copies only"] {
            let mut renderer = renderer(false);
            let app = App {
                alpha: 0.6,
                scrolled: 0,
                last_line: 6,
                typed: 3,
                moved: 0,
            };
            let (mut scene, mut spare) = (Scene::default(), Scene::default());
            let mut cells = scene_glyphs(&renderer, 0);
            let mut layer = None;
            app.scene_over(&renderer, &mut scene, |scene| {
                layer = Some(scene.paint_cells(PICTURE, cells.iter().copied()));
            });
            let layer = layer.unwrap();
            let (mut gpu, mut start) = (Vec::new(), 0.);
            const WARM: usize = 8;
            for frame in 0..WARM + 40 {
                let next = scene_glyphs(&renderer, frame + 1);
                let steps = steps(&cells, &next);
                cells = next;
                assert!(scene.change_cells(&layer, &mut spare, steps));
                if what == "whole" {
                    let kept = renderer.kept.as_mut().unwrap();
                    kept.forget();
                    kept.pace = Pace::default();
                }
                std::thread::sleep(Duration::from_millis(pause));
                if frame == WARM {
                    start = charged();
                }
                objc2::rc::autoreleasepool(|_| {
                    let (_, mut work) = renderer.render_kept(&scene, size, 1.).unwrap().unwrap();
                    if matches!(what, "empty pass" | "copies only") {
                        let kept = renderer.kept.take().unwrap();
                        let empty = ScenePart::default();
                        let newest = kept.newest.unwrap();
                        let other = (newest + 1) % kept.surfaces.len();
                        let mut writer = InstanceBufferWriter::new(
                            &renderer.device,
                            &renderer.instance_buffer_pool,
                            renderer.is_unified_memory,
                        )
                        .unwrap();
                        let copied = if what == "empty pass" {
                            &[][..]
                        } else {
                            &kept.copied
                        };
                        let areas = [
                            writer.write(&empty.areas).unwrap(),
                            writer.write(copied).unwrap(),
                        ];
                        let bindings = write_instances(
                            &empty.scene,
                            &[],
                            &mut renderer.path_scratch,
                            &mut writer,
                        )
                        .unwrap();
                        let part = Part {
                            changed: &empty,
                            copied,
                            newest: Some(&kept.surfaces[other].texture),
                            pipelines: &kept.pipelines,
                        };
                        let texture = kept.surfaces[newest].texture.clone();
                        work = MetalRenderer::draw_part(
                            &renderer,
                            part,
                            &areas,
                            &bindings,
                            &texture,
                            size,
                            &mut Vec::new(),
                        )
                        .unwrap();
                        writer.finish();
                        renderer.kept = Some(kept);
                    }
                    work.commit();
                    work.waitUntilCompleted();
                    if frame >= WARM {
                        gpu.push((work.GPUEndTime() - work.GPUStartTime()) * 1e3);
                    }
                });
            }
            let frames = gpu.len() as f64;
            println!(
                "every {pause:3} ms, {what:12} from start to end {:.3} ms, charged {:.3} ms",
                gpu.iter().sum::<f64>() / frames,
                (charged() - start) / frames,
            );
        }
    }
}
