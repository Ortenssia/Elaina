pub mod diagnostics;
pub mod lumos_acceptance;
pub mod lumos_release;
pub mod release_gate;
pub mod reliability;
pub mod v3_release;
pub mod v4_release;

#[cfg(test)]
mod soak_tests;

#[cfg(test)]
mod multimodal_scheduling_tests;

#[cfg(debug_assertions)]
pub mod stardust_ownership;

#[cfg(debug_assertions)]
pub mod stardust_prompts;

#[cfg(debug_assertions)]
pub mod stardust_image_cards;

#[cfg(debug_assertions)]
pub mod stardust_global_settings;

#[cfg(debug_assertions)]
pub mod stardust_workbench;

#[cfg(debug_assertions)]
pub mod stardust_workspaces;

#[cfg(debug_assertions)]
pub mod stardust_resources;

#[cfg(debug_assertions)]
pub mod stardust_drawing;

#[cfg(debug_assertions)]
pub mod stardust_agent;

#[cfg(debug_assertions)]
pub mod stardust_code;

#[cfg(test)]
mod dialogue_ownership_tests;
