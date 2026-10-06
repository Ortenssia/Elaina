pub mod diagnostics;
pub mod lumos_acceptance;
pub mod lumos_simulation;
pub mod mcp_fixture;
pub mod reliability;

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
mod stardust_mcp;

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
