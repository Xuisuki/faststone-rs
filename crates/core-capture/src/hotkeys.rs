use std::collections::HashMap;

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    CaptureFullScreen,
    CaptureActiveWindow,
    CaptureRegion,
}

pub struct HotkeyBridge {
    _manager: GlobalHotKeyManager,
    id_to_action: HashMap<u32, HotkeyAction>,
}

impl HotkeyBridge {
    /// Register default FastStone-style capture hotkeys:
    /// Ctrl+Shift+1 = Full screen, Ctrl+Shift+2 = Active window, Ctrl+Shift+3 = Region
    pub fn register_defaults() -> anyhow::Result<Self> {
        let manager = GlobalHotKeyManager::new()?;
        let mut id_to_action = HashMap::new();

        let mods = Modifiers::CONTROL | Modifiers::SHIFT;
        let bindings = [
            (HotKey::new(Some(mods), Code::Digit1), HotkeyAction::CaptureFullScreen),
            (HotKey::new(Some(mods), Code::Digit2), HotkeyAction::CaptureActiveWindow),
            (HotKey::new(Some(mods), Code::Digit3), HotkeyAction::CaptureRegion),
        ];

        for (hk, action) in bindings {
            if manager.register(hk).is_ok() {
                id_to_action.insert(hk.id(), action);
            }
        }

        Ok(Self {
            _manager: manager,
            id_to_action,
        })
    }

    pub fn poll_actions(&self) -> Vec<HotkeyAction> {
        let mut out = Vec::new();
        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if ev.state == HotKeyState::Pressed {
                if let Some(&action) = self.id_to_action.get(&ev.id) {
                    out.push(action);
                }
            }
        }
        out
    }
}
