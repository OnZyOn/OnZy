/// Runs in its own content world: the page can neither see nor call any of it.
enum PageScript {
    static let source = #"""
    (() => {
      if (window.onzy) return;
      // Once a password field, always a secret: "show password" turns it into a plain text field.
      const secrets = new WeakSet();
      const remember = root => { for (const e of root.querySelectorAll('input[type=password]')) secrets.add(e); };
      const isSecret = e => {
        if (!(e instanceof HTMLInputElement)) return false;
        const hint = (e.autocomplete || '') + ' ' + e.name + ' ' + e.id;
        if (e.type === 'password' || /password|passwd|heslo|one-time-code|\botp\b|\bcc-|card.?num|cvv|cvc/i.test(hint)) secrets.add(e);
        return secrets.has(e);
      };
      remember(document);
      new MutationObserver(list => {
        for (const m of list) {
          if (m.type === 'attributes' && m.oldValue === 'password') secrets.add(m.target);
          for (const n of m.addedNodes) if (n.nodeType === 1) { if (n.matches('input[type=password]')) secrets.add(n); remember(n); }
        }
      }).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ['type'], attributeOldValue: true });

      const visible = e => {
        const r = e.getBoundingClientRect(), s = getComputedStyle(e);
        return r.width > 0 && r.height > 0 && s.visibility !== 'hidden' && s.display !== 'none' && Number(s.opacity) > 0.05;
      };
      const short = (t, n = 120) => (t || '').replace(/\s+/g, ' ').trim().slice(0, n);
      const name = e => short(e.getAttribute('aria-label') || (e.labels && e.labels[0] && e.labels[0].innerText) || e.placeholder
        || (e.type === 'submit' || e.type === 'button' ? e.value : '') || e.innerText || e.title || (e.querySelector('img') || {}).alt || e.name);
      const selector = 'a[href],button,input:not([type=hidden]),textarea,select,summary,[role=button],[role=link],[role=checkbox],[role=tab],[role=menuitem],[contenteditable=true]';
      const info = e => {
        const tag = e.tagName.toLowerCase();
        const link = tag === 'a' && /^https?:/.test(e.href) && !e.hasAttribute('download') && !e.hasAttribute('onclick');
        const field = (tag === 'input' && !['submit', 'button', 'checkbox', 'radio', 'image', 'reset', 'file'].includes(e.type)) || tag === 'textarea' || e.isContentEditable;
        const kind = isSecret(e) ? 'secret' : e.type === 'file' ? 'file' : link ? 'link' : field ? 'field' : tag === 'select' ? 'select' : 'button';
        const out = { kind, name: name(e) };
        if (link) out.href = e.href;
        if (kind === 'field') out.value = short(e.isContentEditable ? e.innerText : e.value);
        if (kind === 'select') { out.value = short((e.selectedOptions[0] || {}).text); out.options = [...e.options].slice(0, 40).map(o => short(o.text, 60)); }
        if (e.type === 'checkbox' || e.type === 'radio') out.checked = e.checked;
        return out;
      };
      let refs = new Map(), next = 1;
      const find = ref => { const e = refs.get(Number(ref)); return e && e.isConnected ? e : null; };
      const setValue = (e, text) => {
        e.focus();
        if (e.isContentEditable) e.innerText = text;
        else Object.getOwnPropertyDescriptor(e instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype, 'value').set.call(e, text);
        e.dispatchEvent(new InputEvent('input', { bubbles: true, data: text })); e.dispatchEvent(new Event('change', { bubbles: true }));
      };
      const passwordField = () => [...document.querySelectorAll('input')].find(e => e.type === 'password' && visible(e));
      const userField = p => {
        const all = [...(p && p.form ? p.form : document).querySelectorAll('input')].filter(e => ['text', 'email', 'tel', ''].includes(e.type) && visible(e) && !isSecret(e));
        return all.find(e => /user|email|login/i.test(e.autocomplete + e.name + e.id + e.type)) || all.at(-1);
      };

      window.onzy = {
        snapshot() {
          refs = new Map();
          const elements = [];
          for (const e of document.querySelectorAll(selector)) {
            if (elements.length >= 250) break;
            if (!visible(e) || e.disabled) continue;
            const ref = next++; refs.set(ref, e); elements.push({ ref, ...info(e) });
          }
          return { title: document.title, text: (document.body ? document.body.innerText : '').replace(/\n{3,}/g, '\n\n').slice(0, 20000), elements };
        },
        describe(ref) { const e = find(ref); return e ? info(e) : null; },
        click(ref) { const e = find(ref); if (!e) return false; e.scrollIntoView({ block: 'center' }); e.click(); return true; },
        type(ref, text, submit) {
          const e = find(ref); if (!e || isSecret(e)) return false;
          if (e instanceof HTMLSelectElement) {
            const o = [...e.options].find(o => short(o.text, 60) === text); if (!o) return false;
            e.value = o.value; e.dispatchEvent(new Event('change', { bubbles: true })); return true;
          }
          setValue(e, text);
          if (submit) {
            const go = e.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true, cancelable: true }));
            if (go && e.form) e.form.requestSubmit();
          }
          return true;
        },
        fillLogin(user, password) {
          const p = passwordField(), u = userField(p);
          if (!p && !u) return false;
          if (u && user) setValue(u, user);
          if (p) { secrets.add(p); setValue(p, password); }
          return true;
        }
      };

      // Offer to save a login the person has just typed.
      const offer = () => {
        const p = passwordField(); if (!p || !p.value) return;
        const u = userField(p);
        window.webkit.messageHandlers.onzyLogin.postMessage({ user: u ? u.value : '', password: p.value });
      };
      document.addEventListener('submit', offer, true);
      document.addEventListener('click', e => { if (e.isTrusted && e.target.closest && e.target.closest('button,input[type=submit],[role=button]')) offer(); }, true);
    })();
    """#
}
