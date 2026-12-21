use super::*;
use online::MODELS;
use onzy::lang::{tr, trf};

struct Change {
    id: &'static str,
    connected: bool,
    result: std::result::Result<(), String>,
}

#[derive(Default)]
pub(super) struct Catalog {
    pub open: bool,
    pub changed: bool,
    available: Option<Vec<&'static str>>,
    refresh: Option<mpsc::Receiver<Option<Vec<&'static str>>>>,
    focus: bool,
    confirmed_free: bool,
    editing: Option<&'static str>,
    secret: String,
    notice: String,
    pending: Option<mpsc::Receiver<Change>>,
}

fn update_selection(settings: &mut V, id: &str, connected: bool) {
    let legacy = list(&settings["onlineFree"])
        .iter()
        .map(s)
        .filter(|id| id.ends_with(":free"));
    settings["onlineFree"] = json!(
        MODELS
            .iter()
            .filter(|m| if m.id == id {
                connected
            } else {
                list(&settings["onlineFree"]).iter().any(|key| key == m.id)
            })
            .map(|m| m.id)
            .chain(legacy)
            .collect::<Vec<_>>()
    );
    if !connected && let Some(map) = settings["routing"].as_object_mut() {
        for models in map.values_mut().filter_map(V::as_array_mut) {
            models.retain(|m| m["provider"] != "groq" || m["model"] != id);
        }
    }
}

impl Catalog {
    pub(super) fn pending_change(&self) -> bool {
        self.pending.is_some() || !self.secret.is_empty()
    }

    fn start(
        &mut self,
        ctx: &Context,
        id: &'static str,
        connected: bool,
        reuse: Option<&'static str>,
    ) {
        let secret = std::mem::take(&mut self.secret);
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.notice = if connected {
            tr("Ověřuji přihlášení…")
        } else {
            tr("Odhlašuji model…")
        }
        .into();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = if connected {
                online::connect(id, secret, reuse)
            } else {
                online::disconnect(id)
            };
            let _ = tx.send(Change {
                id,
                connected,
                result: result.map_err(|e| e.to_string()),
            });
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, settings: &mut V, db: &Store) {
        let Some(rx) = &self.pending else {
            return;
        };
        let change = match rx.try_recv() {
            Ok(c) => c,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => {
                self.pending = None;
                self.notice = tr("Změna přihlášení byla přerušena.").into();
                return;
            }
        };
        self.pending = None;
        if let Err(e) = change.result {
            self.notice = e;
            return;
        }
        self.editing = None;
        update_selection(settings, change.id, change.connected);
        self.changed = true;
        if let Err(e) = db.save("settings.json", settings) {
            self.notice = trf("Nastavení se nepodařilo uložit · {}", &[&(e)]);
            return;
        }
        let name = online::lookup(change.id).map_or(change.id, |m| m.name);
        self.notice = if change.connected {
            trf("{} · přihlášeno. Pro chat vyberte Free.", &[&(name)])
        } else {
            trf("{} · odhlášeno z tohoto počítače.", &[&(name)])
        };
    }

    pub fn preview_login(&mut self) {
        self.open = true;
        self.editing = Some(MODELS[0].id);
        self.focus = true;
    }
    fn refresh(&mut self, ctx: &Context, settings: &V) {
        if online::selected(settings).next().is_none() {
            return;
        }
        let settings = settings.clone();
        if self.refresh.is_some() || std::env::var_os("ONZY_OFFLINE").is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.refresh = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(online::available(&settings).ok());
            ctx.request_repaint();
        });
    }
    pub fn show(&mut self, ctx: &Context, settings: &mut V, db: &Store, busy: bool) {
        self.poll(settings, db);
        if !self.open {
            return;
        }
        if self.refresh.is_none() && self.available.is_none() && self.notice.is_empty() {
            self.refresh(ctx, settings);
        }
        if let Some(rx) = &self.refresh
            && let Ok(data) = rx.try_recv()
        {
            self.available = data;
            self.refresh = None;
            if self.available.is_none() {
                self.notice = tr("Dostupnost modelů se nepodařilo ověřit.").into();
            }
        }
        let mut open = true;
        let active = online::selected(settings).collect::<Vec<_>>();
        let height = (ctx.content_rect().height() - 110.).clamp(240., 420.);
        Window::new(tr("Free · online modely")).open(&mut open).collapsible(false).resizable(false)
            .default_pos(ctx.content_rect().center()-vec2(294.,(height+60.)*0.5)).show(ctx,|ui|{
            control_spacing(ui);
            ui.set_width(560.);
            ui.horizontal(|ui|{
                ui.heading("Groq Cloud · Free");
                if self.refresh.is_some(){ui.spinner();}else if !active.is_empty() && ui.small_button(tr("Obnovit")).clicked(){self.notice.clear();self.refresh(ctx,settings);}
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                    ui.weak(trf("Připojeno {} z {}", &[&(active.len()), &(MODELS.len())]));
                });
            });
            ui.weak(tr("Seřazeno orientačně podle kvality. Používejte pouze účet Groq Free bez platební metody. Po vyčerpání kvóty se model pozastaví."));
            ui.label(tr("Groq obdrží zadání i kontext. OnZy nedokáže ověřit tarif. Klíč placeného účtu může způsobit poplatky."));
            if !self.notice.is_empty(){ui.label(&self.notice);}
            if list(&settings["onlineFree"]).iter().any(|id|s(id).ends_with(":free")) {
                ui.weak(tr("OpenRouter je odpojený. Původní klíče zůstaly v úložišti tohoto počítače."));
                if ui.add_enabled(!busy,Button::new(tr("Odstranit místní klíče OpenRouteru"))).clicked(){
                    self.notice=match online::remove_legacy_keys(){
                        Ok(())=>{
                            if let Some(ids)=settings["onlineFree"].as_array_mut(){ids.retain(|id|!s(id).ends_with(":free"));}
                            match db.save("settings.json",settings){Ok(())=>tr("Klíče byly odstraněny.").into(),Err(e)=>e.to_string()}
                        },
                        Err(e)=>e.to_string()
                    };
                }
            }
            if busy{ui.weak(tr("Účty lze měnit po dokončení úlohy."));}
            ui.separator();
            let disabled=busy||self.pending.is_some();
            ui.add_enabled_ui(!disabled,|ui|{
                if let Some(id)=self.editing && let Some(model)=online::lookup(id){
                    surface(ui,|ui|{
                        ui.strong(trf("Přihlásit · {}", &[&(model.name)]));
                        ui.hyperlink_to(tr("Ověřit tarif u Groq ↗"),"https://console.groq.com/settings/billing");
                        ui.checkbox(&mut self.confirmed_free,tr("Používám účet Groq Free bez platební metody"));
                        if let Some(other)=active.iter().find(|m|m.id!=id)
                            && ui.add_enabled(self.confirmed_free,Button::new(trf("Použít účet jako u {}", &[&(other.name)]))).clicked(){
                                self.start(ctx,id,true,Some(other.id));
                            }
                        ui.hyperlink_to(tr("Získat API klíč na Groq ↗"),"https://console.groq.com/keys");
                        let input=ui.add(TextEdit::singleline(&mut self.secret).password(true).hint_text(tr("API klíč Groq")).desired_width(f32::INFINITY));
                        if std::mem::take(&mut self.focus) {input.request_focus();}
                        ui.weak(tr("Klíč se uloží do systémového úložiště zvlášť pro tento model. Odhlášení odstraní pouze jeho místní kopii."));
                        ui.horizontal(|ui|{
                            if ui.add_enabled(self.confirmed_free && !self.secret.trim().is_empty(),Button::new(tr("Přihlásit"))).clicked(){self.start(ctx,id,true,None);}
                            if ui.button(tr("Zrušit")).clicked(){self.editing=None;self.secret.clear();self.notice.clear();}
                        });
                    });
                    return;
                }
                ScrollArea::vertical().id_salt("free_models").min_scrolled_height(height-160.).max_height(height-160.).scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysVisible).show(ui,|ui|{
                    ui.set_width(ui.available_width()-10.);
                    ui.collapsing(tr("Další služby na webu · ověřte si tarif"),|ui|{
                        ui.weak(tr("Otevřou se v prohlížeči. OnZy jim neposílá zadání ani soubory."));
                        for (name,url,terms) in [
                            (tr("Adobe Firefly · obrázky a video"),"https://firefly.adobe.com/",tr("Zdarma s denním limitem")),
                            (tr("Perplexity · vyhledávání"),"https://www.perplexity.ai/",tr("Základní tarif Standard zdarma")),
                            ("Meshy · 3D","https://www.meshy.ai/cs",tr("Omezený tarif zdarma na webu")),
                            ("ChatXPR","https://chatxpr.ai/?country=cz",tr("Placená zkouška, automatické obnovení")),
                            (tr("All Chatbots AI · obrázky"),"https://allchatbots.ai/images",tr("Předplatné, zkouška může přejít na placený tarif")),
                            (tr("Chatbox AI · obrázky"),"https://chat-box.ai/app/image",tr("Placené předplatné")),
                        ]{
                            ui.horizontal_wrapped(|ui|{ui.hyperlink_to(name,url);ui.weak(terms);});
                        }
                    });
                    for (i,model) in MODELS.iter().enumerate(){
                        let connected=active.iter().any(|m|m.id==model.id);
                        let missing=self.available.as_ref().is_some_and(|ids|!ids.contains(&model.id));
                        ui.push_id(model.id,|ui|{
                            ui.horizontal(|ui|{
                                let (r,_)=ui.allocate_exact_size(vec2(32.,44.),Sense::hover());
                                ui.painter().text(r.center(),Align2::CENTER_CENTER,(i+1).to_string(),bold(14.),if connected{color(ui.visuals().dark_mode,0x087846,0x4adb95)}else{ui.visuals().weak_text_color()});
                                ui.vertical(|ui|{
                                    ui.set_width(ui.available_width()-118.);
                                    ui.spacing_mut().item_spacing.y=2.;
                                    ui.label(RichText::new(model.name).font(bold(14.))).on_hover_text(model.id);
                                    if missing{ui.weak(tr("Dočasně mimo bezplatnou nabídku"));}else{ui.weak(tr(model.use_for));}
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                                    let title=if connected{tr("Odhlásit")}else{tr("Přidat")};
                                    if ui.add_enabled(connected || !missing,Button::new(title).min_size(vec2(98.,26.))).clicked(){
                                        self.notice.clear();
                                        if connected{self.start(ctx,model.id,false,None);}else{self.confirmed_free=false;self.editing=Some(model.id);self.focus=true;}
                                    }
                                });
                            });
                        });
                        if i+1<MODELS.len(){ui.separator();}
                    }
                });
            });
        });
        if !open || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.open = false;
            self.available = None;
            self.focus = false;
            self.editing = None;
            self.secret.clear();
            self.notice.clear();
        }
    }
}
#[test]
fn logout_is_per_model() {
    let mut cfg = json!({"routing":{"quick":[{"provider":"groq","model":MODELS[0].id},{"provider":"gemini","model":"test"}]}});
    update_selection(&mut cfg, MODELS[2].id, true);
    update_selection(&mut cfg, MODELS[0].id, true);
    assert_eq!(cfg["onlineFree"], json!([MODELS[0].id, MODELS[2].id]));
    update_selection(&mut cfg, MODELS[0].id, false);
    assert_eq!(cfg["onlineFree"], json!([MODELS[2].id]));
    assert_eq!(list(&cfg["routing"]["quick"]).len(), 1);
}
