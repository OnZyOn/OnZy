//! User-entered logins specific to this app. Never enumerate other apps' items,
//! query page fields, send credentials to models or submit a form.
use eframe::egui::*;
use objc2::{
    class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use objc2_foundation::{
    MainThreadMarker, NSData, NSDictionary, NSError, NSMutableDictionary, NSNumber, NSString,
};
use objc2_web_kit::{WKContentWorld, WKWebView};
use onzy::lang::{tr, trf};
use std::sync::mpsc;
type Query = NSMutableDictionary<NSString, AnyObject>;
#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecClass: *const NSString;
    static kSecClassGenericPassword: *const NSString;
    static kSecAttrService: *const NSString;
    static kSecAttrAccount: *const NSString;
    static kSecValueData: *const NSString;
    static kSecReturnData: *const NSString;
    fn SecItemAdd(q: *const Query, result: *mut *mut AnyObject) -> i32;
    fn SecItemUpdate(q: *const Query, attributes: *const Query) -> i32;
    fn SecItemDelete(q: *const Query) -> i32;
    fn SecItemCopyMatching(q: *const Query, out: *mut *mut NSData) -> i32;
}
#[link(name = "LocalAuthentication", kind = "framework")]
unsafe extern "C" {}
fn query(origin: &str, user: &str) -> Retained<Query> {
    let q = Query::new();
    // SAFETY: Security constants are exported immutable CFStrings, toll-free
    // bridged to NSString. NSMutableDictionary retains the inserted values.
    unsafe {
        q.insert(&*kSecClass, &*kSecClassGenericPassword);
        q.insert(
            &*kSecAttrService,
            &NSString::from_str(&format!("local.onzy.app.v04.web {origin}")),
        );
        q.insert(&*kSecAttrAccount, &NSString::from_str(user));
    }
    q
}
fn checked(status: i32) -> onzy::Result<()> {
    match status {
        0 => Ok(()),
        -25300 => Err(tr("Pro toto jméno nemáte u webu uložené heslo.").into()),
        _ => Err(trf("Klíčenka · {}", &[&(status)]).into()),
    }
}
fn save(origin: &str, user: &str, secret: &str) -> onzy::Result<()> {
    let q = query(origin, user);
    let attr = Query::new();
    let data = NSData::with_bytes(secret.as_bytes());
    // SAFETY: query and attributes stay alive during synchronous Security calls.
    unsafe {
        attr.insert(&*kSecValueData, &data);
        let status = SecItemUpdate(&*q, &*attr);
        if status == -25300 {
            q.insert(&*kSecValueData, &data);
            checked(SecItemAdd(&*q, std::ptr::null_mut()))
        } else {
            checked(status)
        }
    }
}
fn fill(origin: &str, user: &str, web: &WKWebView, mtm: MainThreadMarker) -> onzy::Result<()> {
    let q = query(origin, user);
    // SAFETY: request one data result. SecItemCopyMatching returns a +1 CFData.
    // WebKit receives data as arguments in an isolated content world, never source.
    unsafe {
        q.insert(&*kSecReturnData, &NSNumber::numberWithBool(true));
        let mut data = std::ptr::null_mut();
        checked(SecItemCopyMatching(&*q, &mut data))?;
        let data = Retained::from_raw(data).ok_or(tr("Chybí položka"))?;
        let raw = data.to_vec();
        let params = NSDictionary::<NSString, AnyObject>::from_slices(
            &[
                &*NSString::from_str("site"),
                &*NSString::from_str("login"),
                &*NSString::from_str("secret"),
            ],
            &[
                &*NSString::from_str(origin),
                &*NSString::from_str(user),
                &*NSString::from_str(std::str::from_utf8(&raw)?),
            ],
        );
        let body = NSString::from_str(
            r#"
 if(location.origin!==site || window!==window.top || !isSecureContext) return;
 const fields=Array.from(document.querySelectorAll('input[type=password]')).filter(e=>e.getClientRects().length && !e.disabled && !e.readOnly);
 if(fields.length!==1) return;
 const password=fields[0], form=password.form;
 if(!form || new URL(form.action,location.href).origin!==site || password.autocomplete==='new-password') return;
 const name=form.querySelector('input[autocomplete=username],input[type=email],input[type=text]');
 if(name && name.getClientRects().length) name.value=login;
 password.value=secret;
 password.dispatchEvent(new Event('input',{bubbles:true}));
 "#,
        );
        web.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &body,
            Some(&params),
            None,
            &WKContentWorld::defaultClientWorld(mtm),
            None,
        );
    }
    Ok(())
}
#[derive(Default)]
pub struct Vault {
    origin: String,
    user: String,
    password: String,
    notice: String,
    pending: Option<(Retained<AnyObject>, mpsc::Receiver<bool>, String, bool)>,
}
impl Vault {
    pub fn show(&mut self, ui: &mut Ui, web: &WKWebView, mtm: MainThreadMarker) {
        // SAFETY: read the actual main-frame URL on the AppKit thread, not the address editor.
        let origin = unsafe { web.URL() }
            .and_then(|u| u.absoluteString())
            .and_then(|s| url::Url::parse(&s.to_string()).ok())
            .filter(|u| {
                u.scheme() == "https"
                    && u.host().is_some()
                    && u.username().is_empty()
                    && u.password().is_none()
            })
            .map(|u| u.origin().ascii_serialization())
            .unwrap_or_default();
        if origin != self.origin {
            *self = Self {
                origin,
                ..Default::default()
            };
        }
        if self.origin.is_empty() {
            ui.small(tr("Klíčenka je dostupná na HTTPS."));
            return;
        }
        ui.small(trf("Klíčenka OnZy · {}", &[&(self.origin)]));
        if let Some((_, rx, user, delete)) = &self.pending
            && let Ok(ok) = rx.try_recv()
        {
            let result = if !ok {
                Err(tr("Ověření zrušeno").into())
            } else if *delete {
                // SAFETY: deletion is restricted to this app, website and explicitly chosen user.
                unsafe { checked(SecItemDelete(&*query(&self.origin, user))) }
            } else {
                fill(&self.origin, user, web, mtm)
            };
            self.notice = match result {
                Err(e) => e.to_string(),
                Ok(()) if *delete => tr("Smazáno").into(),
                Ok(()) => tr("Zkontrolujte přihlašovací formulář.").into(),
            };
            self.pending = None;
        }
        ui.add_enabled_ui(self.pending.is_none(),|ui|{
 ui.horizontal(|ui|{
 ui.add(TextEdit::singleline(&mut self.user).hint_text(tr("Jméno nebo e-mail")).desired_width(150.));
 ui.add(TextEdit::singleline(&mut self.password).password(true).hint_text(tr("Nové heslo")).desired_width(115.));
 if ui.add_enabled(!self.user.trim().is_empty()&&!self.password.is_empty(),Button::new(tr("Uložit"))).clicked(){
 self.notice=match save(&self.origin,&self.user,&self.password){Ok(())=>tr("Uloženo").into(),Err(e)=>e.to_string()};
 self.password.clear();
 }
 });
 ui.horizontal(|ui|{
 for (delete,label) in [(false,tr("Vyplnit po ověření")),(true,tr("Smazat z Klíčenky"))]{
 if ui.add_enabled(!self.user.trim().is_empty(),Button::new(label)).clicked(){
 let(tx,rx)=mpsc::channel();let ctx=ui.ctx().clone();
 let callback=block2::RcBlock::new(move|allowed:Bool,_:*mut NSError|{let _=tx.send(allowed.as_bool());ctx.request_repaint();});
 // SAFETY: LAPolicyDeviceOwnerAuthentication is 2. Callback only posts a decision.
 unsafe{
 let auth:Retained<AnyObject>=msg_send![class!(LAContext),new];
 let reason=NSString::from_str(&format!("{label} · {} · {}",self.origin,self.user));
 let _:()=msg_send![&*auth,evaluatePolicy:2isize,localizedReason:&*reason,reply:&*callback];
 self.pending=Some((auth,rx,self.user.clone(),delete));
 }
 }
 }
 });
 });
        if !self.notice.is_empty() {
            ui.small(&self.notice);
        }
    }
}
