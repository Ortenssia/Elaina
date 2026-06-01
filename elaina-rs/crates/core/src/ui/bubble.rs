use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::interface::bus::EventBus;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BubbleState {
    pub text: String,
    pub visible: bool,
}

/// Manages the speech bubble UI state, driven by EventBus events.
pub struct BubbleController {
    state: Arc<Mutex<BubbleState>>,
}

impl BubbleController {
    pub fn new(event_bus: &EventBus) -> Self {
        let state = Arc::new(Mutex::new(BubbleState::default()));
        let mut rx = event_bus.subscribe();
        let state_clone = state.clone();

        tokio::spawn(async move {
            while let Ok(event) = rx.recv().await {
                if let Ok(mut s) = state_clone.lock() {
                    match event {
                        crate::interface::event_types::AppEvent::Ui(crate::interface::event_types::UiEvent::BubbleShow {
                            text,
                            ..
                        }) => {
                            s.text = text;
                            s.visible = true;
                        }
                        crate::interface::event_types::AppEvent::Ui(crate::interface::event_types::UiEvent::BubbleHide) => {
                            s.visible = false;
                        }
                        _ => {}
                    }
                }
            }
        });

        Self { state }
    }

    pub fn current(&self) -> BubbleState {
        self.state.lock().unwrap().clone()
    }
}
