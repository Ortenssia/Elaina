use crate::interface::character_types::{HitZone, OutfitVoiceGroups};
use crate::interface::object::AppObject;
use crate::infra::loader::character::{CharacterDescriptor, OutfitDescriptor};

pub trait CharacterObject: AppObject {
    fn descriptor(&self) -> &CharacterDescriptor;
    fn active_outfit(&self) -> &OutfitDescriptor;
    fn expression_for_mood(&self, mood: &str) -> String;

    fn hit_zones(&self) -> &[HitZone] {
        &self.active_outfit().hit_zones
    }

    fn voice_groups(&self) -> &OutfitVoiceGroups {
        &self.active_outfit().voice_groups
    }

    fn lore_scope(&self) -> &[String] {
        &self.active_outfit().lore_scope
    }
}
