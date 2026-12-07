//! Diálogos de transferência de ficheiros (IND$FILE): formulário e progresso.

use egui::{Color32, Key, RichText};
use std::path::PathBuf;
use tn3270_core::ft::{Direction, HostType, RecordFormat, SpaceUnits, TransferHandle, TransferOutcome, TransferPhase, TransferRequest};
use tn3270_core::i18n::{tr, trf, Language};
use tn3270_core::session::TransferStartError;

pub struct TransferForm {
    pub req: TransferRequest,
    pub local: String,
    pub buffer_size: u16,
    pub error: Option<String>,
}

/// Resultado de uma passagem pelo formulário.
pub enum FormAction {
    None,
    Cancel,
    Start,
}

fn arrow(d: Direction) -> &'static str {
    if d == Direction::Send {
        "⬆"
    } else {
        "⬇"
    }
}

pub fn title(l: Language, d: Direction) -> String {
    tr(l, if d == Direction::Send { "FtSend" } else { "FtReceive" }).trim_end_matches('…').to_string()
}

pub fn start_error_text(l: Language, e: &TransferStartError) -> String {
    match e {
        TransferStartError::NotConnected => tr(l, "NotConnected").to_string(),
        TransferStartError::Busy => tr(l, "FtErrBusy").to_string(),
        TransferStartError::NoDft => tr(l, "FtErrNoDft").to_string(),
        TransferStartError::KeyboardLocked => tr(l, "FtErrLocked").to_string(),
        TransferStartError::NoInputField => tr(l, "FtErrNoField").to_string(),
        TransferStartError::FieldTooSmall { needed, available } => trf(l, "FtErrFieldSmall", &[available, needed]),
        TransferStartError::Local(m) => m.clone(),
    }
}

/// Texto do resultado: (sucesso?, mensagem).
pub fn outcome_text(l: Language, o: &TransferOutcome) -> (bool, String) {
    match o {
        TransferOutcome::Success(m) => (true, trf(l, "FtHostSays", &[m])),
        TransferOutcome::HostError(m) => (false, trf(l, "FtHostSays", &[m])),
        TransferOutcome::LocalError(m) => (false, m.clone()),
        TransferOutcome::Cancelled => (false, tr(l, "FtCancelled").to_string()),
        TransferOutcome::NoResponse(lines) => {
            let mut t = tr(l, "FtNoResponse").to_string();
            if !lines.is_empty() {
                t += "\n\n";
                t += &trf(l, "FtHostScreen", &[&lines.join("\n")]);
            }
            (false, t)
        }
    }
}

impl TransferForm {
    pub fn new(mut req: TransferRequest, direction: Direction, buffer_size: u16) -> TransferForm {
        req.direction = direction;
        let local = req.local_file.display().to_string();
        TransferForm { req, local, buffer_size, error: None }
    }

    /// Valida e devolve o pedido final.
    pub fn validate(&mut self, l: Language) -> Option<TransferRequest> {
        self.req.local_file = PathBuf::from(self.local.trim());
        if self.req.host_file.trim().is_empty() {
            self.error = Some(tr(l, "FtHostRequired").into());
            return None;
        }
        if self.local.trim().is_empty() {
            self.error = Some(tr(l, "FtLocalRequired").into());
            return None;
        }
        if self.req.direction == Direction::Receive && self.req.local_file.exists() && !self.req.append && !self.req.overwrite {
            self.error = Some(tr(l, "FtErrLocalExists").into());
            return None;
        }
        Some(self.req.clone())
    }

    fn browse(&mut self) {
        let current = PathBuf::from(self.local.trim());
        let mut dlg = rfd::FileDialog::new();
        if let Some(dir) = current.parent().filter(|d| d.is_dir()) {
            dlg = dlg.set_directory(dir);
        }
        let picked = if self.req.direction == Direction::Send {
            dlg.pick_file()
        } else {
            let name = current.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| suggested_name(&self.req.host_file));
            dlg.set_file_name(name).save_file()
        };
        if let Some(p) = picked {
            self.local = p.display().to_string();
            if self.req.direction == Direction::Receive && p.exists() {
                // O diálogo do sistema já perguntou se substitui
                self.req.overwrite = true;
            }
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, l: Language) -> FormAction {
        let mut action = FormAction::None;
        let send = self.req.direction == Direction::Send;
        ui.set_width(620.0);
        ui.heading(format!("{}  {}", arrow(self.req.direction), title(l, self.req.direction)));
        ui.label(RichText::new(tr(l, "FtCursorHint")).small().weak());
        ui.add_space(6.0);
        egui::Grid::new("ft_grid").num_columns(2).min_col_width(170.0).spacing([12.0, 6.0]).show(ui, |ui| {
            let local_row = |ui: &mut egui::Ui, form: &mut TransferForm| {
                ui.label(tr(l, "FtLocalFile"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut form.local).desired_width(380.0));
                    if ui.button(tr(l, "FtBrowse")).clicked() {
                        form.browse();
                    }
                });
                ui.end_row();
            };
            let host_row = |ui: &mut egui::Ui, form: &mut TransferForm| {
                ui.label(tr(l, "FtHostFile"));
                ui.vertical(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut form.req.host_file).desired_width(380.0).font(egui::TextStyle::Monospace));
                    ui.label(RichText::new(tr(l, "FtHostFileHint")).small().weak());
                    if form.req.host_type == HostType::Tso {
                        if let Some((full, member)) = tn3270_core::ft::tso_quote_suggestion(&form.req.host_file, tr(l, "FtMemberWord")) {
                            ui.label(
                                RichText::new(format!("⚠ {}", trf(l, "FtTsoQuoteHint", &[&full, &member])))
                                    .small()
                                    .color(Color32::from_rgb(255, 200, 90)),
                            );
                        }
                    }
                });
                ui.end_row();
            };
            // A origem aparece primeiro
            if send {
                local_row(ui, self);
                host_row(ui, self);
            } else {
                host_row(ui, self);
                local_row(ui, self);
            }

            ui.label(tr(l, "FtHostSystem"));
            ui.horizontal(|ui| {
                for h in HostType::ALL {
                    ui.radio_value(&mut self.req.host_type, h, h.label());
                }
            });
            ui.end_row();

            ui.label(tr(l, "FtMode"));
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.req.ascii, true, tr(l, "FtText"));
                    ui.radio_value(&mut self.req.ascii, false, tr(l, "FtBinary"));
                });
                ui.add_enabled_ui(self.req.ascii, |ui| {
                    ui.checkbox(&mut self.req.crlf, tr(l, "FtCrlf"));
                    ui.checkbox(&mut self.req.remap, tr(l, "FtRemap"));
                });
                if send {
                    ui.checkbox(&mut self.req.append, tr(l, "FtAppendHost"));
                } else {
                    if ui.checkbox(&mut self.req.overwrite, tr(l, "FtOverwrite")).changed() && self.req.overwrite {
                        self.req.append = false;
                    }
                    if ui.checkbox(&mut self.req.append, tr(l, "FtAppendLocal")).changed() && self.req.append {
                        self.req.overwrite = false;
                    }
                }
            });
            ui.end_row();
        });

        if send && self.req.host_type != HostType::Cics {
            ui.add_space(4.0);
            egui::CollapsingHeader::new(tr(l, "FtNewDataSet")).default_open(self.req.recfm != RecordFormat::Default).show(ui, |ui| {
                egui::Grid::new("ft_ds").num_columns(2).min_col_width(170.0).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(tr(l, "FtRecfm"));
                    ui.horizontal(|ui| {
                        let names = [
                            ("FtRecfmDefault", RecordFormat::Default),
                            ("FtRecfmFixed", RecordFormat::Fixed),
                            ("FtRecfmVariable", RecordFormat::Variable),
                            ("FtRecfmUndefined", RecordFormat::Undefined),
                        ];
                        for (key, f) in names {
                            if f == RecordFormat::Undefined && self.req.host_type != HostType::Tso {
                                continue;
                            }
                            ui.radio_value(&mut self.req.recfm, f, tr(l, key));
                        }
                    });
                    ui.end_row();
                    ui.label("LRECL");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.req.lrecl).range(0..=32760));
                        if self.req.host_type == HostType::Tso {
                            ui.label("BLKSIZE");
                            ui.add(egui::DragValue::new(&mut self.req.blksize).range(0..=32760));
                        }
                    });
                    ui.end_row();
                    if self.req.host_type == HostType::Tso {
                        ui.label(tr(l, "FtSpace"));
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut self.req.primary_space).range(0..=99999));
                            ui.add(egui::DragValue::new(&mut self.req.secondary_space).range(0..=99999));
                            egui::ComboBox::from_id_salt("ft_units").selected_text(units_label(l, self.req.units)).show_ui(ui, |ui| {
                                for u in SpaceUnits::ALL {
                                    ui.selectable_value(&mut self.req.units, u, units_label(l, u));
                                }
                            });
                            if self.req.units == SpaceUnits::Avblock {
                                ui.add(egui::DragValue::new(&mut self.req.avblock).range(1..=32760));
                            }
                        });
                        ui.end_row();
                    }
                });
            });
        }

        ui.add_space(4.0);
        egui::Grid::new("ft_extra").num_columns(2).min_col_width(170.0).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label(tr(l, "FtExtra"));
            ui.add(egui::TextEdit::singleline(&mut self.req.extra).desired_width(380.0).font(egui::TextStyle::Monospace));
            ui.end_row();
            ui.label(tr(l, "FtBufferSize"));
            ui.add(
                egui::DragValue::new(&mut self.buffer_size)
                    .range(tn3270_core::ft::MIN_BUFFER_SIZE..=tn3270_core::ft::MAX_BUFFER_SIZE)
                    .speed(64),
            );
            ui.end_row();
            ui.label(tr(l, "FtCommand"));
            ui.label(RichText::new(self.req.command()).monospace().color(Color32::from_rgb(120, 220, 140)));
            ui.end_row();
        });

        if let Some(e) = &self.error {
            ui.add_space(4.0);
            ui.colored_label(Color32::from_rgb(255, 120, 120), format!("⚠ {e}"));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(tr(l, "Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                action = FormAction::Cancel;
            }
            if ui.button(RichText::new(format!("{}  {}", arrow(self.req.direction), tr(l, "FtStart"))).strong()).clicked() {
                action = FormAction::Start;
            }
        });
        action
    }
}

fn units_label(l: Language, u: SpaceUnits) -> String {
    match u {
        SpaceUnits::Default => tr(l, "FtRecfmDefault").into(),
        SpaceUnits::Tracks => tr(l, "FtUnitsTracks").into(),
        SpaceUnits::Cylinders => tr(l, "FtUnitsCylinders").into(),
        SpaceUnits::Avblock => tr(l, "FtUnitsBlocks").into(),
    }
}

/// Nome local sugerido a partir do nome no host:
/// `'USER.JCL(TESTE)'` → `teste.txt`, `'USER.DADOS.CSV'` → `user.dados.csv`, `PROFILE EXEC A` → `profile.exec`.
pub fn suggested_name(host: &str) -> String {
    let h = host.trim().trim_start_matches('(').trim_matches('\'');
    if let (Some(a), Some(b)) = (h.find('('), h.find(')')) {
        if b > a + 1 {
            return format!("{}.txt", h[a + 1..b].to_lowercase());
        }
    }
    let parts: Vec<&str> = h.split_whitespace().collect();
    let name = match parts.as_slice() {
        [] => "download".to_string(),
        [one] => one.to_lowercase(),
        [fname, ftype, ..] => format!("{}.{}", fname.to_lowercase(), ftype.to_lowercase()),
    };
    name.replace(['/', '\\', ':'], "_")
}

/// Janela de progresso. Devolve false quando o utilizador a fecha.
pub fn show_progress(ui: &mut egui::Ui, l: Language, handle: &TransferHandle) -> bool {
    let st = handle.status();
    let mut keep = true;
    ui.set_width(560.0);
    ui.heading(format!("{}  {}", arrow(st.direction), title(l, st.direction)));
    let (from, to) = match st.direction {
        Direction::Send => (st.local_file.display().to_string(), st.host_file.clone()),
        Direction::Receive => (st.host_file.clone(), st.local_file.display().to_string()),
    };
    ui.label(RichText::new(format!("{from}\n→ {to}")).monospace());
    ui.label(RichText::new(&st.command).small().weak().monospace());
    ui.add_space(6.0);
    match &st.phase {
        TransferPhase::Finished(o) => {
            let (ok, text) = outcome_text(l, o);
            let (icon, head, color) = if ok {
                ("✔", tr(l, "FtDone"), Color32::from_rgb(120, 220, 140))
            } else {
                ("✖", tr(l, "FtFailed"), Color32::from_rgb(255, 120, 120))
            };
            ui.label(RichText::new(format!("{icon}  {head}")).strong().color(color));
            ui.label(text);
            ui.label(trf(l, "FtBytes", &[&st.bytes]));
            ui.add_space(8.0);
            if ui.button(tr(l, "Close")).clicked() || ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Escape)) {
                keep = false;
            }
        }
        phase => {
            let text = match phase {
                TransferPhase::Starting => tr(l, "FtStarting").to_string(),
                TransferPhase::Cancelling => tr(l, "FtCancelling").to_string(),
                _ => trf(l, "FtBytes", &[&st.bytes]),
            };
            match st.total.filter(|t| *t > 0 && *phase == TransferPhase::Running) {
                Some(total) => {
                    ui.add(egui::ProgressBar::new(st.bytes as f32 / total as f32).show_percentage().animate(true));
                }
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                    });
                }
            }
            ui.label(format!("{text}   ({:.0} s)", st.started.elapsed().as_secs_f32()));
            ui.add_space(8.0);
            let cancelling = *phase == TransferPhase::Cancelling;
            if ui.add_enabled(!cancelling, egui::Button::new(tr(l, "Cancel"))).clicked()
                || (!cancelling && ui.input(|i| i.key_pressed(Key::Escape)))
            {
                handle.cancel();
            }
        }
    }
    keep
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert_eq!(super::suggested_name("'IBMUSER.JCL(TESTE)'"), "teste.txt");
        assert_eq!(super::suggested_name("'IBMUSER.DADOS.CSV'"), "ibmuser.dados.csv");
        assert_eq!(super::suggested_name("PROFILE EXEC A"), "profile.exec");
    }
}
