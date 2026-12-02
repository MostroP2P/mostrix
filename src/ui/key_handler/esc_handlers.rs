use crate::ui::key_handler::confirmation::{create_key_input_state, handle_confirmation_esc};
use crate::ui::key_handler::settings::load_blossom_servers_for_ui;
use crate::ui::{AdminMode, AdminTab, AppState, Tab, UiMode, UserMode, UserRole, UserTab};

/// Handle Esc key
pub fn handle_esc_key(app: &mut AppState) -> bool {
    // Returns true if should continue, false if should break
    let default_mode = match app.user_role {
        UserRole::User => UiMode::UserMode(UserMode::Normal),
        UserRole::Admin => UiMode::AdminMode(AdminMode::Normal),
    };
    match &mut app.mode {
        UiMode::UserMode(UserMode::CreatingOrder(_)) => {
            // Esc explicitly discards the form: drop any saved draft.
            app.order_form_draft = None;
            app.mode = default_mode.clone();
            true
        }
        UiMode::UserMode(UserMode::ConfirmingOrder { form, .. }) => {
            // Cancel confirmation, go back to form
            app.mode = UiMode::UserMode(UserMode::CreatingOrder(form.clone()));
            true
        }
        UiMode::UserMode(UserMode::TakingOrder(_)) => {
            // Cancel taking order, return to normal mode
            app.mode = default_mode.clone();
            true
        }
        UiMode::UserMode(UserMode::WaitingForMostro(_))
        | UiMode::UserMode(UserMode::WaitingTakeOrder(_))
        | UiMode::UserMode(UserMode::WaitingAddInvoice) => {
            // Can't cancel while waiting
            true
        }
        UiMode::HelpPopup(_, ref previous_mode)
        | UiMode::SettingsInstructionsPopup(_, ref previous_mode) => {
            app.mode = (**previous_mode).clone();
            true
        }
        UiMode::SaveAttachmentPopup(_) => {
            app.mode = UiMode::AdminMode(AdminMode::ManagingDispute);
            true
        }
        UiMode::ObserverSaveAttachmentPopup(_) => {
            app.mode = default_mode.clone();
            true
        }
        UiMode::UserSaveAttachmentPopup(_, _) => {
            app.mode = UiMode::UserMode(UserMode::Normal);
            true
        }
        UiMode::UserSendAttachmentPicker(_) => {
            crate::ui::send_attachment_picker::close_user_send_attachment_picker(app);
            true
        }
        UiMode::OperationResult(_) => {
            if app.fatal_exit_on_close {
                return false;
            }
            // Close result popup. If on Disputes in Progress, stay there and return to ManagingDispute.
            if matches!(app.active_tab, Tab::Admin(AdminTab::DisputesInProgress)) {
                app.mode = UiMode::AdminMode(AdminMode::ManagingDispute);
            } else if !matches!(
                app.active_tab,
                Tab::Admin(AdminTab::Settings)
                    | Tab::User(UserTab::Settings)
                    | Tab::Admin(AdminTab::Observer)
                    | Tab::User(UserTab::Messages)
            ) {
                app.active_tab = Tab::first(app.user_role);
                app.mode = default_mode.clone();
            } else {
                app.mode = default_mode.clone();
            }
            true
        }
        UiMode::NewMessageNotification(ref notification, ref action, _) => {
            // Keep post-retry replacement-invoice asks reopenable after Esc — Mostro
            // will not resend `add-invoice`.
            if matches!(action, mostro_core::prelude::Action::AddInvoice)
                && (notification.body.is_some()
                    || notification
                        .order_id
                        .is_some_and(|id| app.orders_needing_replacement_invoice.contains(&id)))
            {
                if let Some(oid) = notification.order_id {
                    app.orders_needing_replacement_invoice.insert(oid);
                }
            }
            // Dismiss notification; if take-order finished while this popup was open, show that result now.
            app.mode = if let Some(r) = app.pending_post_take_operation_result.take() {
                UiMode::operation_result(r)
            } else {
                default_mode.clone()
            };
            true
        }
        UiMode::ConfirmSavedLnAddressForInvoice(..) => {
            app.mode = if let Some(r) = app.pending_post_take_operation_result.take() {
                UiMode::operation_result(r)
            } else {
                default_mode.clone()
            };
            true
        }
        UiMode::ViewingMessage(_) => {
            // Dismiss message view popup
            app.mode = default_mode.clone();
            true
        }
        UiMode::RatingOrder(_) => {
            app.mode = default_mode.clone();
            true
        }
        UiMode::AdminMode(AdminMode::AddSolver(_))
        | UiMode::AdminMode(AdminMode::SetupAdminKey(_))
        | UiMode::AddMostroPubkey(_)
        | UiMode::SelectMostroInstance(_)
        | UiMode::AddRelay(_)
        | UiMode::RemoveRelay(..)
        | UiMode::AlertSettings(_)
        | UiMode::AddBlossomServer(_)
        | UiMode::LinkWatchdogKey(_)
        | UiMode::LinkWatchdogCode(..)
        | UiMode::RemoveBlossomServer(..)
        | UiMode::AddLnAddress(_)
        | UiMode::AddCurrency(_) => {
            // Dismiss key input popup
            app.mode = default_mode.clone();
            true
        }
        UiMode::AdminMode(AdminMode::ConfirmAddSolver {
            solver_pubkey,
            permission,
            ..
        }) => {
            // Cancel confirmation, go back to input
            app.mode = handle_confirmation_esc(solver_pubkey, |input| {
                UiMode::AdminMode(AdminMode::AddSolver(crate::ui::AddSolverState {
                    key_input: create_key_input_state(input),
                    permission: *permission,
                }))
            });
            true
        }
        UiMode::AdminMode(AdminMode::ConfirmAdminKey(key_string, _)) => {
            app.mode = handle_confirmation_esc(key_string, |input| {
                UiMode::AdminMode(AdminMode::SetupAdminKey(create_key_input_state(input)))
            });
            true
        }
        UiMode::ConfirmMostroPubkey(_, _) => {
            app.mode = UiMode::SelectMostroInstance(
                crate::ui::mostro_instances::MostroInstancePicker::default(),
            );
            true
        }
        UiMode::ConfirmRelay(relay_string, _) => {
            app.mode = handle_confirmation_esc(relay_string, |input| {
                UiMode::AddRelay(create_key_input_state(input))
            });
            true
        }
        UiMode::ConfirmBlossomServer(server, _) => {
            app.mode = handle_confirmation_esc(server, |input| {
                UiMode::AddBlossomServer(create_key_input_state(input))
            });
            true
        }
        UiMode::ConfirmLnAddress(addr, _) => {
            app.mode = handle_confirmation_esc(addr, |input| {
                UiMode::AddLnAddress(create_key_input_state(input))
            });
            true
        }
        UiMode::ConfirmClearLnAddress(_) => {
            app.mode = default_mode.clone();
            true
        }
        UiMode::ConfirmCurrency(currency_string, _) => {
            app.mode = handle_confirmation_esc(currency_string, |input| {
                UiMode::AddCurrency(create_key_input_state(input))
            });
            true
        }
        UiMode::ConfirmClearCurrencies(_) => {
            // Cancel clearing - return to normal mode
            app.mode = default_mode.clone();
            true
        }
        UiMode::ConfirmRemoveRelay(_, picker_index, _) => {
            // Cancel removal - return to the relay picker on the same row
            let relays = crate::settings::load_settings_from_disk()
                .map(|s| s.relays)
                .unwrap_or_default();
            app.mode = UiMode::RemoveRelay(*picker_index, relays);
            true
        }
        UiMode::ConfirmRestoreDefaultRelays(_) => {
            app.mode = default_mode.clone();
            true
        }
        UiMode::ConfirmRemoveBlossomServer(_, picker_index, _) => {
            let servers = load_blossom_servers_for_ui();
            app.mode = UiMode::RemoveBlossomServer(*picker_index, servers);
            true
        }
        UiMode::ConfirmRestoreDefaultBlossomServers(_) => {
            app.mode = default_mode.clone();
            true
        }
        UiMode::ConfirmDeleteHistoryOrder(_, _)
        | UiMode::ConfirmBulkDeleteHistory(_)
        | UiMode::ConfirmRestoreSession(_) => {
            app.mode = default_mode.clone();
            true
        }
        UiMode::ConfirmGenerateNewKeys(_) => {
            // Cancel warning, return to normal mode
            app.mode = default_mode.clone();
            true
        }
        UiMode::ImportSeedWords(_) => {
            app.mode = default_mode.clone();
            true
        }
        UiMode::ConfirmImportSeed(mnemonic, _) => {
            app.mode = UiMode::ImportSeedWords(create_key_input_state(mnemonic.as_str()));
            true
        }
        UiMode::ConfirmTradeIndexSync(_, _) => {
            app.mode = default_mode.clone();
            true
        }
        UiMode::BackupNewKeys { .. } => {
            if app.backup_requires_restart {
                // Trigger in-process runtime reload handled by main loop.
                app.pending_key_reload = true;
                app.mode = UiMode::operation_result(crate::ui::OperationResult::Info(
                    "Reloading keys and resetting active session...".to_string(),
                ));
                true
            } else {
                // First-launch backup flow / View Seed Words: no runtime key swap.
                app.mode = default_mode.clone();
                true
            }
        }
        UiMode::ConfirmExit(_) => {
            // Cancel exit - return to normal mode
            app.mode = default_mode.clone();
            true
        }
        UiMode::AdminMode(AdminMode::ConfirmTakeDispute { .. })
        | UiMode::AdminMode(AdminMode::SelectTakeoverDispute { .. }) => {
            app.mode = crate::ui::key_handler::admin_handlers::admin_dispute_home_mode(app);
            true
        }
        UiMode::AdminMode(AdminMode::SelectRecoverTakenDisputes { .. }) => {
            app.mode = UiMode::AdminMode(AdminMode::ManagingDispute);
            true
        }
        UiMode::AdminMode(AdminMode::ConfirmRecoverTakenDisputes {
            candidates,
            cursor,
            checked,
            ..
        }) => {
            app.mode = UiMode::AdminMode(AdminMode::SelectRecoverTakenDisputes {
                candidates: candidates.clone(),
                cursor: *cursor,
                checked: checked.clone(),
            });
            true
        }
        UiMode::AdminMode(AdminMode::ConfirmDeleteAdminDispute { .. }) => {
            app.mode = UiMode::AdminMode(AdminMode::ManagingDispute);
            true
        }
        UiMode::AdminMode(AdminMode::WaitingTakeDispute(_))
        | UiMode::AdminMode(AdminMode::WaitingRecoverTakenDisputes)
        | UiMode::AdminMode(AdminMode::WaitingDeleteAdminDispute) => {
            // Can't cancel while waiting for Mostro / local DB
            true
        }
        // Read-only query: cancelling just stops waiting; the late reply is
        // dropped because the mode no longer carries its `seq`.
        UiMode::AdminMode(AdminMode::WaitingOrderInfo { return_to, .. })
        | UiMode::AdminMode(AdminMode::OrderInfoView { return_to, .. }) => {
            app.mode = (**return_to).clone();
            true
        }
        UiMode::AdminMode(AdminMode::ReviewingDisputeForFinalization {
            slash_submenu_open,
            dispute_id,
            selected_button_index,
            bond,
            slash_submenu_index,
            ..
        }) => {
            if *slash_submenu_open {
                app.mode = UiMode::AdminMode(AdminMode::ReviewingDisputeForFinalization {
                    dispute_id: *dispute_id,
                    selected_button_index: *selected_button_index,
                    bond: *bond,
                    slash_submenu_open: false,
                    slash_submenu_index: *slash_submenu_index,
                });
            } else {
                app.mode = UiMode::AdminMode(AdminMode::ManagingDispute);
            }
            true
        }
        UiMode::AdminMode(AdminMode::ConfirmFinalizeDispute {
            dispute_id,
            is_settle,
            bond,
            ..
        }) => {
            app.mode = UiMode::AdminMode(AdminMode::ReviewingDisputeForFinalization {
                dispute_id: *dispute_id,
                selected_button_index: if *is_settle { 0 } else { 1 },
                bond: *bond,
                slash_submenu_open: false,
                slash_submenu_index: bond.choice_index(),
            });
            true
        }
        UiMode::AdminMode(AdminMode::WaitingDisputeFinalization(_)) => {
            // Can't cancel while waiting
            true
        }
        UiMode::AdminMode(AdminMode::WaitingAddSolver) => {
            // Can't cancel while waiting
            true
        }
        _ => {
            // Esc on My Trades INSERT → COMMAND (keep draft + owner for this
            // order/channel). Never exits the app. Ownership is revalidated on
            // the next edit/send or when the sidebar projection changes.
            if matches!(app.active_tab, Tab::User(UserTab::MyTrades))
                && app.mode.user_my_trades_interactive()
                && app.order_chat_input_enabled
            {
                app.order_chat_input_enabled = false;
            }
            // Esc on dispute chat INSERT → COMMAND (keep draft), like My Trades.
            if matches!(app.active_tab, Tab::Admin(AdminTab::DisputesInProgress))
                && matches!(app.mode, UiMode::AdminMode(AdminMode::ManagingDispute))
                && app.admin_chat_input_enabled
            {
                app.admin_chat_input_enabled = false;
            }
            // Observer: Esc dismisses inline error only (Ctrl+L Clear wipes all).
            if matches!(app.active_tab, Tab::Admin(AdminTab::Observer))
                && app.observer_inputs_editable()
                && app.observer_error.is_some()
            {
                app.observer_error = None;
            }
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::handle_esc_key;
    use crate::ui::{AdminMode, AdminTab, AppState, Tab, UiMode, UserMode, UserRole, UserTab};

    #[test]
    fn esc_clears_observer_error_outside_copy_selection() {
        let mut app = AppState::new(UserRole::Admin);
        app.active_tab = Tab::Admin(AdminTab::Observer);
        app.mode = UiMode::AdminMode(AdminMode::Normal);
        app.observer_error = Some("relay failed".into());
        assert!(handle_esc_key(&mut app));
        assert!(app.observer_error.is_none());
    }

    #[test]
    fn esc_closes_recover_taken_disputes_picker() {
        let mut app = AppState::new(UserRole::Admin);
        app.active_tab = Tab::Admin(AdminTab::DisputesInProgress);
        app.mode = UiMode::AdminMode(AdminMode::SelectRecoverTakenDisputes {
            candidates: vec![uuid::Uuid::nil()],
            cursor: 0,
            checked: vec![false],
        });

        assert!(handle_esc_key(&mut app));
        assert!(matches!(
            app.mode,
            UiMode::AdminMode(AdminMode::ManagingDispute)
        ));
    }

    #[test]
    fn esc_from_recover_confirm_returns_to_picker() {
        let mut app = AppState::new(UserRole::Admin);
        app.active_tab = Tab::Admin(AdminTab::DisputesInProgress);
        let id = uuid::Uuid::nil();
        app.mode = UiMode::AdminMode(AdminMode::ConfirmRecoverTakenDisputes {
            candidates: vec![id],
            cursor: 0,
            checked: vec![true],
            recover_ids: vec![id],
            selected_button: true,
        });

        assert!(handle_esc_key(&mut app));
        assert!(matches!(
            app.mode,
            UiMode::AdminMode(AdminMode::SelectRecoverTakenDisputes { .. })
        ));
    }

    #[test]
    fn esc_on_takeover_popups_keeps_the_in_progress_chat_usable() {
        for mode in [
            AdminMode::SelectTakeoverDispute {
                candidates: vec![],
                cursor: 0,
            },
            AdminMode::ConfirmTakeDispute {
                dispute_id: uuid::Uuid::nil(),
                takeover: true,
                selected_button: true,
            },
        ] {
            let mut app = AppState::new(UserRole::Admin);
            app.active_tab = Tab::Admin(AdminTab::DisputesInProgress);
            app.mode = UiMode::AdminMode(mode);

            assert!(handle_esc_key(&mut app));

            assert!(matches!(
                app.mode,
                UiMode::AdminMode(AdminMode::ManagingDispute)
            ));
        }
    }

    #[test]
    fn esc_on_the_takeover_picker_from_pending_returns_to_normal() {
        let mut app = AppState::new(UserRole::Admin);
        app.active_tab = Tab::Admin(AdminTab::DisputesPending);
        app.mode = UiMode::AdminMode(AdminMode::SelectTakeoverDispute {
            candidates: vec![],
            cursor: 0,
        });

        assert!(handle_esc_key(&mut app));

        assert!(matches!(app.mode, UiMode::AdminMode(AdminMode::Normal)));
    }

    #[test]
    fn esc_leaves_my_trades_insert_without_exiting() {
        let mut app = AppState::new(UserRole::User);
        app.active_tab = Tab::User(UserTab::MyTrades);
        app.mode = UiMode::UserMode(UserMode::Normal);
        app.order_chat_input_enabled = true;
        app.order_chat_input = "draft".to_string();

        assert!(handle_esc_key(&mut app));
        assert!(!app.order_chat_input_enabled);
        assert_eq!(app.order_chat_input, "draft");
        assert!(matches!(app.mode, UiMode::UserMode(UserMode::Normal)));
    }

    #[test]
    fn esc_closes_delete_admin_dispute_confirm() {
        let mut app = AppState::new(UserRole::Admin);
        app.active_tab = Tab::Admin(AdminTab::DisputesInProgress);
        app.mode = UiMode::AdminMode(AdminMode::ConfirmDeleteAdminDispute {
            dispute_id: "dispute-abc".to_string(),
            selected_button: true,
        });

        assert!(handle_esc_key(&mut app));
        assert!(matches!(
            app.mode,
            UiMode::AdminMode(AdminMode::ManagingDispute)
        ));
    }
}
