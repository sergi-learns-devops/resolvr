use crate::dns::{self, Adapter};
use crate::theme;
use eframe::egui::{self, Margin, RichText};
use std::sync::mpsc::{Receiver, Sender, channel};

/// Resultado de una operación en segundo plano.
enum Event {
    Adapters(Result<Vec<Adapter>, String>),
    Applied(Result<(), String>, String),
    Relaunched(Result<(), String>),
}

enum Action {
    Refresh,
    ApplyCustom,
    ApplyDefault,
    Relaunch,
}

struct App {
    adapters: Vec<Adapter>,
    selected: usize,
    primary: String,
    secondary: String,
    admin: bool,
    show_all: bool,
    busy: bool,
    message: Option<(bool, String)>, // (es_error, texto)
    tx: Sender<Event>,
    rx: Receiver<Event>,
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        theme::install(ctx);
        let (tx, rx) = channel();
        let mut app = App {
            adapters: vec![],
            selected: 0,
            primary: String::new(),
            secondary: String::new(),
            admin: dns::is_admin(),
            show_all: false,
            busy: false,
            message: None,
            tx,
            rx,
        };
        app.refresh(ctx);
        app
    }

    fn spawn(&mut self, ctx: &egui::Context, job: impl FnOnce() -> Event + Send + 'static) {
        self.busy = true;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        self.spawn(ctx, || Event::Adapters(dns::list_adapters()));
    }

    fn current(&self) -> Option<&Adapter> {
        self.adapters.get(self.selected)
    }

    fn apply_custom(&mut self, ctx: &egui::Context) {
        let Some(a) = self.current().cloned() else { return };
        if self.primary.trim().is_empty() {
            self.message = Some((true, "Introduce un DNS primario.".into()));
            return;
        }
        let parsed = dns::parse_ip(&self.primary).and_then(|p| {
            let s = if self.secondary.trim().is_empty() { None } else { Some(dns::parse_ip(&self.secondary)?) };
            if s == Some(p) {
                return Err("El DNS secundario no puede ser igual al primario".to_string());
            }
            Ok((p, s))
        });
        match parsed {
            Ok((p, s)) => {
                self.message = None;
                self.spawn(ctx, move || {
                    Event::Applied(dns::set_dns(a.if_index, p, s), format!("DNS actualizados en '{}'.", a.name))
                });
            }
            Err(e) => self.message = Some((true, e)),
        }
    }

    fn apply_default(&mut self, ctx: &egui::Context) {
        let Some(a) = self.current().cloned() else { return };
        self.message = None;
        self.spawn(ctx, move || {
            Event::Applied(dns::reset_dns(a.if_index), format!("DNS restaurados a automático en '{}'.", a.name))
        });
    }

    /// Procesa los resultados pendientes de los hilos de trabajo.
    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            self.busy = false;
            match ev {
                Event::Adapters(Ok(list)) => {
                    let prev = self.current().map(|a| a.if_index);
                    self.adapters = list;
                    self.selected = prev
                        .and_then(|i| self.adapters.iter().position(|a| a.if_index == i))
                        .or_else(|| self.adapters.iter().position(|a| a.is_up() && a.hardware))
                        .unwrap_or(0);
                }
                Event::Adapters(Err(e)) => {
                    let prefix = match &self.message {
                        Some((false, ok)) => format!("{ok} "),
                        _ => String::new(),
                    };
                    self.message = Some((true, format!("{prefix}No se pudo cargar la lista de adaptadores: {e}")));
                }
                Event::Applied(Ok(()), ok) => {
                    self.message = Some((false, ok));
                    self.refresh(ctx);
                }
                Event::Applied(Err(e), _) => self.message = Some((true, e)),
                Event::Relaunched(Ok(())) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Event::Relaunched(Err(e)) => self.message = Some((true, e)),
            }
        }
    }
}

impl eframe::App for App {
    /// Evita el parpadeo gris al redimensionar: el fondo sigue al tema.
    fn clear_color(&self, v: &egui::Visuals) -> [f32; 4] {
        (if v.dark_mode { theme::DARK.bg } else { theme::LIGHT.bg }).to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain_events(&ctx);
        let mut action: Option<Action> = None;
        let p = theme::palette(ui);

        let frame = egui::Frame::central_panel(ui.style()).inner_margin(Margin::same(16));
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.heading("Resolv");
                ui.label(RichText::new("Configura los servidores DNS de tus adaptadores de red").color(p.text_2));
                ui.add_space(4.0);

                if !self.admin {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Sin permisos de administrador: no se podrán aplicar cambios.").color(p.warn));
                        if ui.add_enabled(!self.busy, egui::Button::new("Reiniciar como administrador")).clicked() {
                            action = Some(Action::Relaunch);
                        }
                    });
                }

                theme::card(ui, "Adaptador de red", |ui| {
                    ui.horizontal(|ui| {
                        let label = self.current().map(|a| a.name.clone()).unwrap_or_else(|| "—".into());
                        let show_all = self.show_all;
                        egui::ComboBox::from_id_salt("adapter").selected_text(label).show_ui(ui, |ui| {
                            for (i, a) in self.adapters.iter().enumerate() {
                                if show_all || (a.is_up() && a.hardware) || i == self.selected {
                                    ui.selectable_value(&mut self.selected, i, format!("{} [{}, {}]", a.name, a.status, a.kind_label()));
                                }
                            }
                        });
                        ui.checkbox(&mut self.show_all, "Mostrar todos");
                        if ui.add_enabled(!self.busy, egui::Button::new("Actualizar")).clicked() {
                            action = Some(Action::Refresh);
                        }
                        if self.busy {
                            ui.spinner();
                        }
                    });
                    if let Some(a) = self.current() {
                        ui.label(RichText::new(format!("{} · {} · {}", a.description, a.kind_label(), a.status)).size(12.0).color(p.text_muted));
                    }
                });

                theme::card(ui, "Configuración actual", |ui| {
                    if let Some(a) = self.current() {
                        egui::Grid::new("current").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
                            ui.label(RichText::new("Modo").color(p.text_2));
                            ui.label(a.mode_label());
                            ui.end_row();
                            ui.label(RichText::new("DNS primario").color(p.text_2));
                            ui.label(RichText::new(a.dns.first().map(String::as_str).unwrap_or("—")).monospace());
                            ui.end_row();
                            ui.label(RichText::new("DNS secundario").color(p.text_2));
                            ui.label(RichText::new(a.dns.get(1).map(String::as_str).unwrap_or("—")).monospace());
                            ui.end_row();
                        });
                    } else {
                        ui.label(RichText::new("No hay ningún adaptador seleccionado.").color(p.text_muted));
                    }
                });

                theme::card(ui, "Nueva configuración", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Perfiles").color(p.text_2));
                        for pr in dns::PROFILES {
                            if ui.button(pr.label).clicked() {
                                self.primary = pr.primary.into();
                                self.secondary = pr.secondary.into();
                            }
                        }
                    });
                    egui::Grid::new("new").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
                        ui.label(RichText::new("DNS primario").color(p.text_2));
                        ui.add(egui::TextEdit::singleline(&mut self.primary).font(egui::TextStyle::Monospace).desired_width(240.0));
                        ui.end_row();
                        ui.label(RichText::new("DNS secundario").color(p.text_2));
                        ui.add(egui::TextEdit::singleline(&mut self.secondary).font(egui::TextStyle::Monospace).desired_width(240.0));
                        ui.end_row();
                    });
                    let can_apply = self.admin && !self.busy && !self.adapters.is_empty();
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(can_apply, |ui| {
                            if ui.button("Aplicar DNS").clicked() {
                                action = Some(Action::ApplyCustom);
                            }
                            if ui.button("Restaurar por defecto (DHCP)").clicked() {
                                action = Some(Action::ApplyDefault);
                            }
                        });
                        if !self.admin {
                            ui.label(RichText::new("(requiere administrador)").color(p.text_muted));
                        }
                    });
                    if let Some((is_err, text)) = &self.message {
                        let color = if *is_err { p.err } else { p.ok };
                        ui.label(RichText::new(text).color(color));
                    }
                });

                theme::card(ui, "Todos los adaptadores", |ui| {
                    egui::Grid::new("all").striped(true).spacing([20.0, 8.0]).show(ui, |ui| {
                        for h in ["Nombre", "Estado", "Tipo", "Modo", "DNS"] {
                            ui.label(RichText::new(h).font(egui::FontId::new(13.0, theme::semibold())).color(p.text_2));
                        }
                        ui.end_row();
                        let mut pick = None;
                        for (i, a) in self.adapters.iter().enumerate() {
                            if ui.selectable_label(i == self.selected, &a.name).clicked() {
                                pick = Some(i);
                            }
                            ui.label(&a.status);
                            ui.label(a.kind_label());
                            ui.label(a.mode_label());
                            ui.label(RichText::new(a.dns.join(", ")).monospace());
                            ui.end_row();
                        }
                        if let Some(i) = pick {
                            self.selected = i;
                        }
                    });
                });
            });
        });

        match action {
            Some(Action::Refresh) => self.refresh(&ctx),
            Some(Action::ApplyCustom) => self.apply_custom(&ctx),
            Some(Action::ApplyDefault) => self.apply_default(&ctx),
            Some(Action::Relaunch) => self.spawn(&ctx, || Event::Relaunched(dns::relaunch_as_admin())),
            None => {}
        }
    }
}

pub fn run() -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([640.0, 720.0]),
        ..Default::default()
    };
    eframe::run_native("Resolv", options, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))))
        .map_err(|e| e.to_string())
}
