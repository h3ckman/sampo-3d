// SPDX-License-Identifier: MPL-2.0
//! A scene: layers in order, and the build volume they're drawn in.

use std::fmt;

use crate::geometry::BedStyle;
use crate::layer::{Bounds, Layer, Stage};
use crate::layers::{BedLayer, HandleLayer, HighlightLayer, MeshLayer};
use crate::{Context, Error};

/// A layer's id in its scene, from 1; 0 is none.
pub type LayerId = u32;

/// What's drawn: layers, each a [`Layer`], and the build volume shaders tint outside of.
///
/// The common layers (meshes, the bed, handles) have shortcuts that make them on first use;
/// others, such as G-code, are added with [`Scene::add_layer`] and reached with
/// [`Scene::layer_mut`].
#[derive(Default)]
pub struct Scene {
    layers: Vec<Option<Box<dyn Layer>>>,
    volume: Option<Bounds>,
    meshes: Option<LayerId>,
    bed: Option<LayerId>,
    handles: Option<LayerId>,
    highlights: Option<LayerId>,
}

impl fmt::Debug for Scene {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scene")
            .field("layers", &self.layers.iter().flatten().count())
            .field("volume", &self.volume)
            .finish()
    }
}

impl Scene {
    pub fn new() -> Scene {
        Scene::default()
    }

    /// Adds a layer; it draws after the layers of its stage already there.
    pub fn add_layer(&mut self, layer: Box<dyn Layer>) -> LayerId {
        self.layers.push(Some(layer));
        self.layers.len() as LayerId
    }

    pub fn remove_layer(&mut self, id: LayerId) {
        if let Some(slot) = id
            .checked_sub(1)
            .and_then(|i| self.layers.get_mut(i as usize))
        {
            *slot = None;
        }
        for shortcut in [
            &mut self.meshes,
            &mut self.bed,
            &mut self.handles,
            &mut self.highlights,
        ] {
            if *shortcut == Some(id) {
                *shortcut = None;
            }
        }
    }

    pub fn layer<T: Layer>(&self, id: LayerId) -> Option<&T> {
        self.slot(id)?.as_any().downcast_ref()
    }

    pub fn layer_mut<T: Layer>(&mut self, id: LayerId) -> Option<&mut T> {
        let index = id.checked_sub(1)? as usize;
        self.layers
            .get_mut(index)?
            .as_mut()?
            .as_any_mut()
            .downcast_mut()
    }

    fn slot(&self, id: LayerId) -> Option<&dyn Layer> {
        self.layers.get(id.checked_sub(1)? as usize)?.as_deref()
    }

    /// The build volume; what lies outside it is tinted.
    pub fn volume(&self) -> Option<Bounds> {
        self.volume
    }

    pub fn set_volume(&mut self, volume: Option<Bounds>) {
        self.volume = volume;
    }

    /// Every layer's bounds together.
    pub fn bounds(&self) -> Option<Bounds> {
        self.layers
            .iter()
            .flatten()
            .filter_map(|l| l.bounds())
            .reduce(Bounds::union)
    }

    pub fn gpu_bytes(&self) -> u64 {
        self.layers.iter().flatten().map(|l| l.gpu_bytes()).sum()
    }

    /// Slots in drawing order: by stage, then by when they were added.
    pub(crate) fn drawing_order(&self) -> Vec<usize> {
        let mut order: Vec<(Stage, usize)> = self
            .layers
            .iter()
            .enumerate()
            .filter_map(|(i, l)| l.as_ref().map(|l| (l.stage(), i)))
            .collect();
        order.sort();
        order.into_iter().map(|(_, i)| i).collect()
    }

    pub(crate) fn layer_at(&mut self, slot: usize) -> &mut dyn Layer {
        self.layers[slot]
            .as_deref_mut()
            .expect("drawing_order lists only filled slots")
    }

    /// The mesh layer, made on first use.
    pub fn meshes(&mut self) -> &mut MeshLayer {
        let id = match self.meshes {
            Some(id) => id,
            None => {
                let id = self.add_layer(Box::new(MeshLayer::new()));
                self.meshes = Some(id);
                id
            }
        };
        self.layer_mut(id).expect("the mesh layer is a MeshLayer")
    }

    pub fn meshes_id(&self) -> Option<LayerId> {
        self.meshes
    }

    /// The handles layer, made on first use.
    pub fn handles(&mut self, context: &Context) -> &mut HandleLayer {
        let id = match self.handles {
            Some(id) => id,
            None => {
                let id = self.add_layer(Box::new(HandleLayer::new(context)));
                self.handles = Some(id);
                id
            }
        };
        self.layer_mut(id)
            .expect("the handles layer is a HandleLayer")
    }

    /// The highlights layer, made on first use.
    pub fn highlights(&mut self, context: &Context) -> &mut HighlightLayer {
        let id = match self.highlights {
            Some(id) => id,
            None => {
                let id = self.add_layer(Box::new(HighlightLayer::new(context)));
                self.highlights = Some(id);
                id
            }
        };
        self.layer_mut(id)
            .expect("the highlights layer is a HighlightLayer")
    }

    /// A plate `size` x by y mm from the origin with a grid every `grid_step` mm, and a build
    /// volume `size` z tall, in the default colours. A zero size removes the bed and the volume.
    pub fn set_bed(
        &mut self,
        context: &Context,
        size: [f32; 3],
        grid_step: f32,
    ) -> Result<(), Error> {
        self.set_bed_styled(context, size, grid_step, &BedStyle::default())
    }

    /// [`Scene::set_bed`] in the given colours.
    pub fn set_bed_styled(
        &mut self,
        context: &Context,
        size: [f32; 3],
        grid_step: f32,
        style: &BedStyle,
    ) -> Result<(), Error> {
        if size[0] <= 0.0 || size[1] <= 0.0 {
            if let Some(id) = self.bed.take() {
                self.remove_layer(id);
            }
            self.volume = None;
            return Ok(());
        }
        if let Some(bed) = self.bed.and_then(|id| self.layer_mut::<BedLayer>(id)) {
            bed.set(context, size, grid_step, style)?;
        } else {
            let bed = BedLayer::new(context, size, grid_step, style)?;
            // Opaque and depth-tested, so its place among the layers doesn't matter.
            self.bed = Some(self.add_layer(Box::new(bed)));
        }
        self.volume = (size[2] > 0.0).then_some(Bounds {
            min: glam::Vec3::new(0.0, 0.0, -0.5),
            max: glam::Vec3::from_array(size),
        });
        Ok(())
    }

    /// Whether any part of a mesh object, by its placed box, lies outside the build volume.
    pub fn is_outside_volume(&self, object: u32) -> bool {
        let (Some(volume), Some(meshes)) = (
            self.volume,
            self.meshes.and_then(|id| self.layer::<MeshLayer>(id)),
        ) else {
            return false;
        };
        meshes.is_outside(object, volume)
    }
}
