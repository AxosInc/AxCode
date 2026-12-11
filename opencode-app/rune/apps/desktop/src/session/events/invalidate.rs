
use rune::Tx;
use serde_json::Value;

use crate::{App, Source};

impl App {
    pub(super) fn invalidate_catalogs_on_event(&mut self, ty: &str, data: &Value, mut tx: Option<&mut Tx>) -> bool {
        if !matches!(
            ty,
            "provider.updated"
                | "model.updated"
                | "config.updated"
                | "credential.updated"
                | "credential.switched"
                | "integration.updated"
                | "command.updated"
                | "skill.updated"
                | "reference.updated"
                | "agent.updated"
                | "shell-select.updated"
        ) {
            return false;
        }
        let mut changed = false;
        let loc = data["eventLocation"]["directory"].as_str();
        let server = crate::servers::runtime::active(self).clone();
        let server_dir = crate::start_location::server_directory(self).map(str::to_owned);
        let active_dir = crate::connect::ConnectHost::agent_directory(self);
        let now = *self.clock;

        if let Some(list) = match ty {
            "provider.updated" => Some(crate::connect::PickerList::Providers),
            "model.updated" => Some(crate::connect::PickerList::Models),
            "config.updated" => Some(crate::connect::PickerList::Config),
            "agent.updated" => Some(crate::connect::PickerList::Agents),
            _ => None,
        } {
            if crate::connect::picker_reads::on_updated(self, list, loc, server_dir.as_deref(), now, tx.as_deref_mut()) {
                changed = true;
            }
            if ty == "agent.updated" {
                self.kernel.slots.get_mut(&crate::mentions::MENTIONS).invalidate_catalog(&server, loc);
            }
        }
        if matches!(ty, "credential.updated" | "credential.switched" | "integration.updated") {
            if crate::connect::on_credential_or_integration_updated(
                self,
                loc,
                server_dir.as_deref(),
                active_dir.as_deref(),
                now,
                tx,
            ) {
                changed = true;
            }
        }
        if ty == "command.updated" {
            self.kernel.slots.get_mut(&crate::add_menu::ADD_MENU).slash.invalidate(&server, loc);
            changed = true;
        }
        if ty == "skill.updated" {
            self.kernel.slots.get_mut(&crate::mentions::MENTIONS).invalidate_catalog(&server, loc);
            crate::settings::pages::extensions::on_skill_updated(self);
            crate::settings::pages::project_extensions::on_updated(self, loc);
            changed = true;
        }
        if ty == "reference.updated" {
            self.kernel.slots.get_mut(&crate::mentions::MENTIONS).invalidate_catalog(&server, loc);
            changed = true;
        }
        if ty == "config.updated" {
            crate::settings::pages::extensions::on_config_updated(self);
            crate::settings::pages::project_extensions::on_updated(self, loc);
        }
        if matches!(ty, "config.updated" | "shell-select.updated") {
            let base = match &*self.source {
                Source::Live { server, .. } => Some(server.base.as_str()),
                Source::Fixture => None,
            };
            crate::terminal::invalidate_terminal_shell(self, base);
        }
        changed
    }
}