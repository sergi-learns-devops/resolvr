use crate::dns::{self, Adapter};
use crate::i18n::{self, Strings};
use crate::theme;
use eframe::egui::{self, Margin, RichText};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

const ICON_RGBA: &[u8] = include_bytes!("../assets/resolvr.rgba");
const ICON_SIZE: u32 = 64;

/// Resultado de una operación en segundo plano.
enum Event {
    Adapters(Result<Vec<Adapter>, String>),
    Applied(Result<(), String>, String),
    Relaunched(Result<(), String>),
    /// El trabajo en segundo plano terminó de forma inesperada (pánico).
    /// Existe para que la UI nunca quede esperando un evento que no llegará.
    Failed(String),
}

enum Action {
    Refresh,
    ApplyCustom,
    ApplyDefault,
    Relaunch,
}

struct App {
    adapters: Vec<Adapter>,
    /// `if_index` del adaptador elegido, nunca la posición en la lista:
    /// Windows recicla índices y el orden cambia al recargar.
    selected: Option<u32>,
    primary: String,
    secondary: String,
    admin: bool,
    show_all: bool,
    /// Operaciones en segundo plano en vuelo. Es un contador, no un flag:
    /// recargar la lista mientras otra operación sigue pendiente es normal.
    in_flight: usize,
    message: Option<(bool, String)>, // (es_error, texto)
    tx: Sender<Event>,
    rx: Receiver<Event>,
    /// Cadenas del idioma detectado al arrancar.
    t: &'static Strings,
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        theme::install(ctx);
        let (tx, rx) = channel();
        let mut app = App {
            adapters: vec![],
            selected: None,
            primary: String::new(),
            secondary: String::new(),
            admin: dns::is_admin(),
            show_all: false,
            in_flight: 0,
            message: None,
            tx,
            rx,
            t: i18n::lang().strings(),
        };
        app.refresh(ctx);
        app
    }

    fn spawn(&mut self, ctx: &egui::Context, job: impl FnOnce() -> Event + Send + 'static) {
        self.in_flight += 1;
        let t = self.t;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(run_guarded(job, t));
            ctx.request_repaint();
        });
    }

    fn busy(&self) -> bool {
        self.in_flight > 0
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        self.spawn(ctx, || Event::Adapters(dns::list_adapters()));
    }

    fn current(&self) -> Option<&Adapter> {
        let ix = self.selected?;
        self.adapters.iter().find(|a| a.if_index == ix)
    }

    fn apply_custom(&mut self, ctx: &egui::Context) {
        let t = self.t;
        let Some(a) = self.current().cloned() else {
            self.message = Some((true, t.choose_adapter_apply.into()));
            return;
        };
        if self.primary.trim().is_empty() {
            self.message = Some((true, t.enter_primary.into()));
            return;
        }
        let parsed = dns::parse_ip_with(&self.primary, t).and_then(|p| {
            let s = if self.secondary.trim().is_empty() { None } else { Some(dns::parse_ip_with(&self.secondary, t)?) };
            if s == Some(p) {
                return Err(t.secondary_equals_primary.to_string());
            }
            Ok((p, s))
        });
        match parsed {
            Ok((p, s)) => {
                self.message = None;
                let (idx, name) = (a.if_index, a.name);
                self.spawn(ctx, move || {
                    let ok = i18n::fmt(t.set_ok, &[&name]);
                    Event::Applied(apply_verified(idx, &name, |i| dns::set_dns_with(i, p, s, t)), ok)
                });
            }
            Err(e) => self.message = Some((true, e)),
        }
    }

    fn apply_default(&mut self, ctx: &egui::Context) {
        let t = self.t;
        let Some(a) = self.current().cloned() else {
            self.message = Some((true, t.choose_adapter_reset.into()));
            return;
        };
        self.message = None;
        let (idx, name) = (a.if_index, a.name);
        self.spawn(ctx, move || {
            let ok = i18n::fmt(t.reset_ok, &[&name]);
            Event::Applied(apply_verified(idx, &name, |i| dns::reset_dns_with(i, t)), ok)
        });
    }

    /// Procesa los resultados pendientes de los hilos de trabajo.
    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            self.in_flight = self.in_flight.saturating_sub(1);
            match ev {
                Event::Adapters(Ok(list)) => {
                    let prev = self.selected;
                    self.adapters = list;
                    // La elevación puede cambiar entre recargas (relanzado como admin).
                    self.admin = dns::is_admin();
                    self.selected = resolve_selection(&self.adapters, prev);
                }
                Event::Adapters(Err(e)) => {
                    let prefix = match &self.message {
                        Some((false, ok)) => format!("{ok} "),
                        _ => String::new(),
                    };
                    self.message = Some((true, format!("{prefix}{}", i18n::fmt(self.t.load_failed, &[&e]))));
                }
                Event::Applied(Ok(()), ok) => {
                    self.message = Some((false, ok));
                    self.refresh(ctx);
                }
                Event::Applied(Err(e), _) => self.message = Some((true, e)),
                Event::Relaunched(Ok(())) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Event::Relaunched(Err(e)) => self.message = Some((true, e)),
                Event::Failed(e) => self.message = Some((true, e)),
            }
        }
    }
}

/// Ejecuta el trabajo del hilo y convierte un pánico en un evento de error.
///
/// Sin esto, un pánico dejaría `in_flight` incrementado para siempre: la
/// interfaz quedaría con todos los controles deshabilitados y el spinner
/// girando, sin forma de recuperarse salvo cerrar la aplicación.
fn run_guarded(job: impl FnOnce() -> Event, t: &'static Strings) -> Event {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)) {
        Ok(ev) => ev,
        Err(_) => Event::Failed(t.unexpected_failure.into()),
    }
}

/// Qué adaptador queda seleccionado después de recargar la lista.
///
/// Se conserva el elegido solo si su `if_index` sigue existiendo: si el
/// adaptador desapareció, el índice puede pertenecer ahora a otro equipo.
fn resolve_selection(list: &[Adapter], prev: Option<u32>) -> Option<u32> {
    prev.filter(|ix| list.iter().any(|a| a.if_index == *ix))
        .or_else(|| list.iter().find(|a| a.is_up() && a.hardware).map(|a| a.if_index))
        .or_else(|| list.first().map(|a| a.if_index))
}

/// Relee los adaptadores y revalida la identidad del elegido antes de escribir.
///
/// La escritura puede ejecutarse hasta 30 s después de la lectura de la lista;
/// sin esta revalidación el DNS termina en el adaptador que hoy ocupa ese
/// índice, no en el que el usuario eligió.
fn apply_verified(if_index: u32, expected_name: &str, op: impl FnOnce(u32) -> Result<(), String>) -> Result<(), String> {
    let list = dns::list_adapters()?;
    dns::verify_target(&list, if_index, expected_name)?;
    op(if_index)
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
        let t = self.t;

        let frame = egui::Frame::central_panel(ui.style()).inner_margin(Margin::same(16));
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.heading("Resolvr");
                ui.label(RichText::new(t.subtitle).color(p.text_2));
                ui.add_space(4.0);

                if !self.admin {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(t.admin_warn).color(p.warn));
                        if ui.add_enabled(!self.busy(), egui::Button::new(t.btn_relaunch_admin)).clicked() {
                            action = Some(Action::Relaunch);
                        }
                    });
                }

                theme::card(ui, t.card_adapter, |ui| {
                    ui.horizontal(|ui| {
                        let label = self.current().map(|a| a.name.clone()).unwrap_or_else(|| "—".into());
                        let show_all = self.show_all;
                        let chosen = self.selected;
                        // Se edita una copia y se aplica al final: mutar `selected`
                        // dentro del bucle cambia el filtro que decide qué
                        // elementos se dibujan, a mitad del render.
                        let mut pick = chosen;
                        egui::ComboBox::from_id_salt("adapter").selected_text(label).show_ui(ui, |ui| {
                            for a in &self.adapters {
                                if show_all || (a.is_up() && a.hardware) || Some(a.if_index) == chosen {
                                    ui.selectable_value(&mut pick, Some(a.if_index), format!("{} [{}, {}]", a.name, a.status, a.kind_label(t)));
                                }
                            }
                        });
                        self.selected = pick;
                        ui.checkbox(&mut self.show_all, t.checkbox_show_all);
                        if ui.add_enabled(!self.busy(), egui::Button::new(t.btn_refresh)).clicked() {
                            action = Some(Action::Refresh);
                        }
                        if self.busy() {
                            ui.spinner();
                        }
                    });
                    if let Some(a) = self.current() {
                        ui.label(RichText::new(format!("{} · {} · {}", a.description, a.kind_label(t), a.status)).size(12.0).color(p.text_muted));
                    }
                });

                theme::card(ui, t.card_current, |ui| {
                    if let Some(a) = self.current() {
                        egui::Grid::new("current").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
                            ui.label(RichText::new(t.lbl_mode).color(p.text_2));
                            ui.label(a.mode_label(t));
                            ui.end_row();
                            ui.label(RichText::new(t.lbl_dns_primary).color(p.text_2));
                            ui.label(RichText::new(a.dns.first().map(String::as_str).unwrap_or("—")).monospace());
                            ui.end_row();
                            ui.label(RichText::new(t.lbl_dns_secondary).color(p.text_2));
                            ui.label(RichText::new(a.dns.get(1).map(String::as_str).unwrap_or("—")).monospace());
                            ui.end_row();
                        });
                    } else {
                        ui.label(RichText::new(t.no_adapter_selected).color(p.text_muted));
                    }
                });

                theme::card(ui, t.card_new, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(t.lbl_profiles).color(p.text_2));
                        for pr in dns::PROFILES {
                            if ui.button(pr.label).clicked() {
                                self.primary = pr.primary.into();
                                self.secondary = pr.secondary.into();
                            }
                        }
                    });
                    egui::Grid::new("new").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
                        ui.label(RichText::new(t.lbl_dns_primary).color(p.text_2));
                        ui.add(egui::TextEdit::singleline(&mut self.primary).font(egui::TextStyle::Monospace).desired_width(240.0));
                        ui.end_row();
                        ui.label(RichText::new(t.lbl_dns_secondary).color(p.text_2));
                        ui.add(egui::TextEdit::singleline(&mut self.secondary).font(egui::TextStyle::Monospace).desired_width(240.0));
                        ui.end_row();
                    });
                    let can_apply = self.admin && !self.busy() && !self.adapters.is_empty();
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(can_apply, |ui| {
                            if ui.button(t.btn_apply).clicked() {
                                action = Some(Action::ApplyCustom);
                            }
                            if ui.button(t.btn_reset).clicked() {
                                action = Some(Action::ApplyDefault);
                            }
                        });
                        if !self.admin {
                            ui.label(RichText::new(t.requires_admin).color(p.text_muted));
                        }
                    });
                    // Restaurar usa -ResetServerAddresses sin -AddressFamily: borra
                    // también los DNS IPv6 manuales, y conviene decirlo antes.
                    ui.label(RichText::new(t.ipv6_note).size(11.0).color(p.text_muted));
                    if let Some((is_err, text)) = &self.message {
                        let color = if *is_err { p.err } else { p.ok };
                        ui.label(RichText::new(text).color(color));
                    }
                });

                theme::card(ui, t.card_all, |ui| {
                    egui::Grid::new("all").striped(true).spacing([20.0, 8.0]).show(ui, |ui| {
                        for h in [t.h_name, t.h_status, t.h_kind, t.h_mode, t.h_dns] {
                            ui.label(RichText::new(h).font(egui::FontId::new(13.0, theme::semibold())).color(p.text_2));
                        }
                        ui.end_row();
                        let mut pick = None;
                        let chosen = self.selected;
                        for a in &self.adapters {
                            if ui.selectable_label(Some(a.if_index) == chosen, &a.name).clicked() {
                                pick = Some(a.if_index);
                            }
                            ui.label(&a.status);
                            ui.label(a.kind_label(t));
                            ui.label(a.mode_label(t));
                            ui.label(RichText::new(a.dns.join(", ")).monospace());
                            ui.end_row();
                        }
                        if let Some(ix) = pick {
                            self.selected = Some(ix);
                        }
                    });
                });
            });
        });

        match action {
            Some(Action::Refresh) => self.refresh(&ctx),
            Some(Action::ApplyCustom) => self.apply_custom(&ctx),
            Some(Action::ApplyDefault) => self.apply_default(&ctx),
            Some(Action::Relaunch) => {
                let t = self.t;
                self.spawn(&ctx, move || Event::Relaunched(dns::relaunch_as_admin_with(t)))
            }
            None => {}
        }
    }
}

pub fn run() -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([640.0, 720.0])
            .with_icon(Arc::new(egui::IconData {
                rgba: ICON_RGBA.to_vec(),
                width: ICON_SIZE,
                height: ICON_SIZE,
            })),
        ..Default::default()
    };
    eframe::run_native("Resolvr", options, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(name: &str, if_index: u32, up: bool, hardware: bool) -> Adapter {
        Adapter {
            name: name.into(),
            if_index,
            status: if up { "Up".into() } else { "Down".into() },
            description: "desc".into(),
            hardware,
            dns: vec![],
            manual: false,
        }
    }

    #[test]
    fn run_guarded_convierte_un_panico_en_evento_de_error() {
        use crate::i18n;
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let ev = run_guarded(|| panic!("falla simulada"), &i18n::ES);
        std::panic::set_hook(prev);
        match ev {
            Event::Failed(m) => assert!(m.contains("falló inesperadamente"), "{m}"),
            _ => panic!("se esperaba Event::Failed"),
        }
    }

    #[test]
    fn run_guarded_avisa_en_ingles_si_se_pide() {
        use crate::i18n;
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let ev = run_guarded(|| panic!("falla simulada"), &i18n::EN);
        std::panic::set_hook(prev);
        match ev {
            Event::Failed(m) => assert!(m.contains("failed unexpectedly"), "{m}"),
            _ => panic!("se esperaba Event::Failed"),
        }
    }

    #[test]
    fn run_guarded_devuelve_el_evento_normal() {
        use crate::i18n;
        match run_guarded(|| Event::Applied(Ok(()), "ok".into()), &i18n::ES) {
            Event::Applied(Ok(()), m) => assert_eq!(m, "ok"),
            _ => panic!("se esperaba Event::Applied(Ok)"),
        }
    }

    #[test]
    fn el_icono_embebido_mide_lo_que_declara() {
        assert_eq!(
            ICON_RGBA.len(),
            (ICON_SIZE * ICON_SIZE * 4) as usize,
            "assets/resolvr.rgba debe ser RGBA de ICON_SIZE x ICON_SIZE"
        );
    }

    #[test]
    fn resolve_selection_conserva_el_indice_elegido() {
        let list = vec![adapter("Wi-Fi", 7, true, true), adapter("Ethernet", 9, true, true)];
        assert_eq!(resolve_selection(&list, Some(9)), Some(9));
    }

    #[test]
    fn resolve_selection_descarta_un_indice_que_desaparecio() {
        let list = vec![adapter("VPN", 3, false, false), adapter("Wi-Fi", 7, true, true)];
        // El índice 11 ya no existe: no se puede quedar apuntando a él.
        assert_eq!(resolve_selection(&list, Some(11)), Some(7));
    }

    #[test]
    fn resolve_selection_cae_al_primero_si_no_hay_fisico_activo() {
        let list = vec![adapter("VPN", 3, false, false), adapter("Wi-Fi", 7, false, true)];
        assert_eq!(resolve_selection(&list, None), Some(3));
        assert_eq!(resolve_selection(&[], None), None);
    }
}
