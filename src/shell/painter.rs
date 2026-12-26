//! Puts unslot's own drawing on the panel: `slot-ui` hands out RGBA faces and
//! lists of [`Draw`]s, and egui's textures and meshes carry both.

use egui_sdl2::egui;
use slot_ui::{Draw, TexId, UndoFace};
use std::collections::HashMap;

/// A texture with its size in canvas units, as `slot-ui` draws take it.
pub(super) type Tex = (TexId, u32, u32);

struct Face {
    tex: egui::TextureHandle,
    w: u32,
    h: u32,
    /// Asked for since the last [`Painter::sweep`].
    used: bool,
}

/// The faces on the GPU, in the slots their [`TexId`]s name.
pub(super) struct Painter {
    ctx: egui::Context,
    faces: Vec<Option<Face>>,
    keys: HashMap<String, usize>,
}

impl Painter {
    pub(super) fn new(ctx: egui::Context) -> Self {
        Self {
            ctx,
            faces: Vec::new(),
            keys: HashMap::new(),
        }
    }

    /// The face under `key`, made the first time it is asked for and dropped
    /// once a frame goes by without it.
    pub(super) fn face(&mut self, key: &str, make: impl FnOnce() -> UndoFace) -> Tex {
        let at = match self.keys.get(key) {
            Some(&at) => at,
            None => {
                let at = self.add(&make());
                self.keys.insert(key.to_string(), at);
                at
            }
        };
        match &mut self.faces[at] {
            Some(face) => {
                face.used = true;
                (TexId::from_raw(at), face.w, face.h)
            }
            None => (TexId::from_raw(at), 0, 0),
        }
    }

    /// A face kept until it is handed back through [`Self::free`].
    pub(super) fn keep(&mut self, face: &UndoFace) -> TexId {
        TexId::from_raw(self.add(face))
    }

    pub(super) fn free(&mut self, tex: TexId) {
        if let Some(at) = self.slot_of(tex) {
            self.faces[at] = None;
        }
    }

    /// Drop every face the frame just built did not ask for.
    pub(super) fn sweep(&mut self) {
        let faces = &mut self.faces;
        self.keys.retain(|_, &mut at| match &mut faces[at] {
            Some(face) if face.used => {
                face.used = false;
                true
            }
            _ => {
                faces[at] = None;
                false
            }
        });
    }

    fn add(&mut self, face: &UndoFace) -> usize {
        // A face with nothing on it still needs a texture to stand for it.
        let blank = face.w == 0 || face.h == 0;
        let image = match blank {
            true => egui::ColorImage::filled([1, 1], egui::Color32::TRANSPARENT),
            false => egui::ColorImage::from_rgba_unmultiplied(
                [face.w as usize, face.h as usize],
                &face.rgba,
            ),
        };
        let tex = self
            .ctx
            .load_texture("face", image, egui::TextureOptions::LINEAR);
        let face = Face {
            tex,
            w: face.w,
            h: face.h,
            used: true,
        };
        match self.faces.iter().position(Option::is_none) {
            Some(at) => {
                self.faces[at] = Some(face);
                at
            }
            None => {
                self.faces.push(Some(face));
                self.faces.len() - 1
            }
        }
    }

    fn slot_of(&self, tex: TexId) -> Option<usize> {
        (0..self.faces.len()).find(|&at| TexId::from_raw(at) == tex)
    }

    /// Paint `draws` in order, `scale` points to a canvas unit.
    pub(super) fn paint(&self, on: &egui::Painter, draws: &[Draw], scale: f32) {
        for draw in draws {
            let whole = [0.0, 0.0, 1.0, 1.0];
            let (x, y, w, h, tex, alpha, uv, turn) = match *draw {
                Draw::Rect { x, y, w, h, colour } => {
                    let [r, g, b, a] = colour.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(x * scale, y * scale),
                        egui::vec2(w * scale, h * scale),
                    );
                    on.rect_filled(rect, 0.0, egui::Color32::from_rgba_unmultiplied(r, g, b, a));
                    continue;
                }
                Draw::Tex {
                    x,
                    y,
                    w,
                    h,
                    tex,
                    alpha,
                } => (x, y, w, h, tex, alpha, whole, 0.0),
                Draw::Part {
                    x,
                    y,
                    w,
                    h,
                    tex,
                    alpha,
                    uv,
                } => (x, y, w, h, tex, alpha, uv, 0.0),
                Draw::Turned {
                    x,
                    y,
                    w,
                    h,
                    tex,
                    alpha,
                    turn,
                } => (x, y, w, h, tex, alpha, whole, turn),
                // A game's picture, which no page of the browser has.
                Draw::Game | Draw::Shot { .. } => continue,
            };
            let Some(face) = self
                .slot_of(tex)
                .and_then(|at| self.faces[at].as_ref())
                .filter(|face| face.w > 0)
            else {
                continue;
            };
            let tint = egui::Color32::from_white_alpha((alpha.clamp(0.0, 1.0) * 255.0) as u8);
            let rect = egui::Rect::from_min_size(
                egui::pos2(x * scale, y * scale),
                egui::vec2(w * scale, h * scale),
            );
            let uv = egui::Rect::from_min_size(egui::pos2(uv[0], uv[1]), egui::vec2(uv[2], uv[3]));
            let mut mesh = egui::Mesh::with_texture(face.tex.id());
            mesh.add_rect_with_uv(rect, uv, tint);
            if turn != 0.0 {
                mesh.rotate(egui::emath::Rot2::from_angle(turn), rect.center());
            }
            on.add(egui::Shape::mesh(mesh));
        }
    }
}

/// `slot-ui`'s cartridge faces come under their own name.
pub(super) fn undo(face: slot_ui::CartFace) -> UndoFace {
    UndoFace {
        rgba: face.rgba,
        w: face.w,
        h: face.h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face() -> UndoFace {
        UndoFace {
            rgba: vec![255; 2 * 3 * 4],
            w: 2,
            h: 3,
        }
    }

    #[test]
    fn a_face_is_made_once_while_it_is_asked_for() {
        let mut painter = Painter::new(egui::Context::default());
        let first = painter.face("a", face);
        painter.sweep();
        assert_eq!(painter.face("a", || panic!("made twice")), first);
        assert_eq!((first.1, first.2), (2, 3));
    }

    #[test]
    fn a_frame_without_a_face_drops_it_and_frees_its_slot() {
        let mut painter = Painter::new(egui::Context::default());
        let a = painter.face("a", face);
        painter.sweep();
        painter.sweep();
        assert!(painter.faces[0].is_none());
        assert_eq!(painter.face("b", face).0, a.0);
    }

    #[test]
    fn a_kept_face_outlives_the_sweeps() {
        let mut painter = Painter::new(egui::Context::default());
        let tex = painter.keep(&face());
        painter.sweep();
        painter.sweep();
        assert!(painter.faces[0].is_some());
        painter.free(tex);
        assert!(painter.faces[0].is_none());
    }
}
