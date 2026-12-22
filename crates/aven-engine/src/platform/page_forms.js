// Tells Aven when the person signs in, starts choosing a password, or stops
// at an address form, and fills what they then ask for. It runs in a world of
// its own: the page can neither read it nor call it. What it reports is still
// what a page shows, so native treats every word of it as untrusted.
(() => {
  "use strict";
  const report = globalThis[__CHANNEL__];
  delete globalThis[__CHANNEL__];
  if (typeof report !== "function" || window !== window.top) return;
  if (location.protocol !== "https:") return;

  const MAX_REPORTS = 60;
  const MAX_FIELDS = 400;
  const WATCH_EVERY_MS = 400;
  const WATCH_FOR_MS = 20_000;

  let reports = 0;
  const send = (kind, more = {}) => {
    if (reports >= MAX_REPORTS) return;
    reports += 1;
    try {
      report(JSON.stringify({ kind, origin: location.origin, ...more }));
    } catch {
      // Aven stopped listening to this page.
    }
  };

  const shown = (field) => {
    const box = field.getBoundingClientRect();
    return (
      field.isConnected &&
      box.width > 0 &&
      box.height > 0 &&
      getComputedStyle(field).visibility !== "hidden"
    );
  };
  /** Whether the person can see `field`, and so what is put there: a page may
   *  hide fields it would like filled. */
  const seen = (field) => {
    const box = field.getBoundingClientRect();
    return (
      shown(field) &&
      box.width >= 8 &&
      box.height >= 8 &&
      box.right + scrollX > 0 &&
      box.bottom + scrollY > 0 &&
      field.checkVisibility({ opacityProperty: true, visibilityProperty: true })
    );
  };
  const words = (field) =>
    `${field.autocomplete} ${field.name} ${field.id} ${field.placeholder ?? ""} ${
      field.getAttribute("aria-label") ?? ""
    }`;
  const tokens = (field) =>
    String(field.autocomplete ?? "")
      .toLowerCase()
      .split(/\s+/);

  // ---- Sign-ins ------------------------------------------------------------

  // Fields that were passwords stay so when the page shows what is typed.
  const secrets = new WeakSet();
  // A card's code or a one-time code is typed in a hidden field too.
  const passing =
    /cvv|cvc|csc|card|security.?code|one.?time|otp|2fa|mfa|\bpin\b/i;
  const isSecret = (field) => {
    if (!(field instanceof HTMLInputElement)) return false;
    if (field.type === "password") secrets.add(field);
    return secrets.has(field) && !passing.test(words(field));
  };
  const isName = (field) =>
    field instanceof HTMLInputElement &&
    ["text", "email", "tel", ""].includes(field.type) &&
    !secrets.has(field);
  const namesSomeone = (field) =>
    tokens(field).some(
      (token) => token === "username" || token === "webauthn",
    ) ||
    field.type === "email" ||
    /user|e-?mail|login|ident|account|compte|utilisateur|benutzer|usuario/i.test(
      words(field),
    );

  /** The fields that go with `field`: its form's, or those around it. */
  const around = (field) => {
    const root = field.form ?? field.getRootNode();
    return Array.from(root.querySelectorAll("input")).slice(0, MAX_FIELDS);
  };
  const secretsIn = (fields) =>
    fields.filter((field) => isSecret(field) && shown(field));

  const nameBefore = (fields, secret) => {
    const before = fields.slice(0, fields.indexOf(secret)).filter(isName);
    const filled = before.filter((field) => field.value);
    const best =
      filled.filter((field) => shown(field) && namesSomeone(field)).pop() ??
      filled.filter((field) => shown(field)).pop() ??
      // The second step of a sign-in often carries the name out of sight.
      filled.filter(namesSomeone).pop();
    return best ? best.value : "";
  };

  /** What is being sent: the password that will be the account's. */
  const typed = (field) => {
    const fields = around(field);
    const filled = secretsIn(fields).filter((secret) => secret.value);
    if (filled.length === 0) return null;
    // Two alike are a new password and its confirmation; otherwise the one
    // the page calls new, or the last.
    const last = filled[filled.length - 1];
    const chosen =
      filled.find((secret) => tokens(secret).includes("new-password")) ??
      (filled.length > 1 ? last : filled[0]);
    return {
      field: chosen,
      name: String(nameBefore(fields, filled[0])).slice(0, 1024),
      secret: String(chosen.value).slice(0, 4096),
    };
  };

  let watching = 0;
  /** Says when the password's field has gone: the site took the sign-in. */
  const watch = (field) => {
    clearInterval(watching);
    const until = Date.now() + WATCH_FOR_MS;
    watching = setInterval(() => {
      const gone = !shown(field);
      if (!gone && Date.now() < until) return;
      clearInterval(watching);
      if (gone) send("gone");
    }, WATCH_EVERY_MS);
  };

  const sent = (field, sure) => {
    const found = typed(field);
    if (!found) {
      // The first of two steps: only the name is asked for.
      const name = around(field).filter(
        (one) => isName(one) && one.value && shown(one) && namesSomeone(one),
      )[0];
      if (name) send("name", { name: String(name.value).slice(0, 1024) });
      return;
    }
    send("sent", { name: found.name, secret: found.secret, sure });
    watch(found.field);
  };

  const listen = (kind, handler) =>
    addEventListener(
      kind,
      (event) => {
        if (!event.isTrusted) return;
        try {
          handler(event);
        } catch {
          // A page mid-change: the next event reads it again.
        }
      },
      { capture: true, passive: true },
    );
  const target = (event) => event.composedPath()[0];

  listen("submit", (event) => {
    const form = target(event);
    if (!(form instanceof HTMLFormElement)) return;
    const first = form.querySelector("input");
    if (first) sent(first, true);
  });
  // Pages without a form send on a key or a click: what is typed is noted,
  // and only counts once the field has gone.
  listen("keydown", (event) => {
    const field = target(event);
    if (
      event.key !== "Enter" ||
      !(field instanceof HTMLInputElement) ||
      field.form
    )
      return;
    if (isSecret(field) || (isName(field) && namesSomeone(field)))
      sent(field, false);
  });
  listen("click", (event) => {
    const pressed = target(event);
    if (!(pressed instanceof Element)) return;
    const button = pressed.closest("button, input[type=button], [role=button]");
    if (!button) return;
    const form = button.closest("form");
    if (
      form?.querySelector(
        "button:not([type=button]):not([type=reset]), input[type=submit]",
      )
    )
      return;
    const root = form ?? button.getRootNode();
    const inputs = Array.from(root.querySelectorAll("input")).slice(
      0,
      MAX_FIELDS,
    );
    const field = secretsIn(inputs)
      .filter((one) => one.value)
      .pop();
    if (!field) return;
    // The eye that shows a password is a button as well.
    const before = field.type;
    setTimeout(() => {
      if (field.type === before) sent(field, false);
    }, 0);
  });

  // ---- Addresses -----------------------------------------------------------

  // The first that matches names the field; the site's own word comes first.
  const PARTS = [
    ["email", ["email"], /e-?mail|courriel/i],
    [
      "phone",
      ["tel", "tel-national"],
      /phone|mobile|\btel|telefon|telefono|portable/i,
    ],
    [
      "given",
      ["given-name"],
      /first.?name|given|prenom|prénom|vorname|\bnombre\b|fname/i,
    ],
    [
      "family",
      ["family-name"],
      /last.?name|family|surname|nom.?de.?famille|nachname|apellido|cognome|lname/i,
    ],
    [
      "organization",
      ["organization"],
      /company|organi[sz]ation|societe|société|firma|empresa|azienda/i,
    ],
    [
      "postal",
      ["postal-code"],
      /zip|postal|postcode|code.?post|\bplz\b|\bcap\b|\bcp\b/i,
    ],
    [
      "city",
      ["address-level2"],
      /city|town|ville|commune|\bort\b|stadt|ciudad|citta|città|cidade/i,
    ],
    [
      "region",
      ["address-level1"],
      /state|region|région|province|provincia|bundesland|county|departement|département/i,
    ],
    [
      "country",
      ["country", "country-name"],
      /country|pays|\bland\b|pais|país|paese/i,
    ],
    [
      "line2",
      ["address-line2"],
      /address.?(line)?.?2|adresse.?2|apartment|appartement|complement|complément|suite|étage/i,
    ],
    [
      "line1",
      ["address-line1", "street-address"],
      /address|adresse|street|\brue\b|strasse|straße|direccion|dirección|indirizzo|endere/i,
    ],
    [
      "name",
      ["name"],
      /full.?name|your.?name|nom.?complet|nom.?et.?prenom|^\s*(off|on)?\s*name\b/i,
    ],
  ];
  const fillable = (field) =>
    (field instanceof HTMLInputElement &&
      ["text", "email", "tel", ""].includes(field.type)) ||
    field instanceof HTMLSelectElement ||
    field instanceof HTMLTextAreaElement;
  const labelOf = (field) =>
    Array.from(field.labels ?? [])
      .map((label) => label.textContent ?? "")
      .join(" ")
      .slice(0, 120);
  const partOf = (field) => {
    if (
      !fillable(field) ||
      field.readOnly ||
      field.disabled ||
      secrets.has(field)
    )
      return null;
    const stated = tokens(field);
    if (
      stated.some(
        (token) => token.startsWith("cc-") || token === "one-time-code",
      )
    )
      return null;
    for (const [part, names] of PARTS)
      if (names.some((name) => stated.includes(name))) return part;
    const text = `${field.name} ${field.id} ${field.placeholder ?? ""} ${
      field.getAttribute("aria-label") ?? ""
    } ${labelOf(field)}`;
    if (/search|recherche|coupon|promo|card|carte|iban/i.test(text))
      return null;
    for (const [part, , pattern] of PARTS) if (pattern.test(text)) return part;
    return null;
  };
  /** The address form `field` is in: its parts, when it asks for a place. */
  const addressAround = (field) => {
    const root = field.form ?? field.getRootNode();
    const parts = new Map();
    for (const one of Array.from(
      root.querySelectorAll("input, select, textarea"),
    ).slice(0, MAX_FIELDS)) {
      const part = partOf(one);
      if (part && !parts.has(part) && seen(one)) parts.set(part, one);
    }
    const place = ["line1", "postal", "city"].filter((part) =>
      parts.has(part),
    ).length;
    return parts.size >= 3 && place >= 2 ? parts : null;
  };

  // ---- What the person stops at ---------------------------------------------

  const said = new WeakMap();
  let choosing = null;
  let addressed = null;
  const joins = (field, fields) =>
    tokens(field).includes("new-password") ||
    secretsIn(fields).length > 1 ||
    /sign.?up|regist|join|create|inscri|creer|créer|anmeld.*neu|registr/i.test(
      `${field.form?.id ?? ""} ${field.form?.name ?? ""} ${field.form?.getAttribute("action") ?? ""} ${location.pathname}`,
    );
  const stopAt = (field) => {
    if (!(field instanceof Element)) return;
    const once = (kind, more) => {
      if (said.get(field) === kind) return;
      said.set(field, kind);
      send(kind, more);
    };
    const fields = field instanceof HTMLInputElement ? around(field) : [];
    if (isSecret(field)) {
      if (tokens(field).includes("current-password") || !joins(field, fields))
        return once("login");
      if (field.value) return;
      choosing = field;
      const most = field.maxLength > 0 ? field.maxLength : 0;
      return once("new", { most });
    }
    if (
      isName(field) &&
      (secretsIn(fields).length === 1 || tokens(field).includes("username"))
    )
      if (namesSomeone(field) && !joins(field, fields)) return once("login");
    const parts = partOf(field) ? addressAround(field) : null;
    if (!parts) return;
    addressed = field;
    once("address");
  };
  listen("focusin", (event) => stopAt(target(event)));
  listen("input", (event) => void isSecret(target(event)));

  // ---- Filling, when the person asks -----------------------------------------

  const put = (field, text) => {
    const kind =
      field instanceof HTMLTextAreaElement
        ? HTMLTextAreaElement
        : HTMLInputElement;
    Object.getOwnPropertyDescriptor(kind.prototype, "value").set.call(
      field,
      text,
    );
    field.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
    field.dispatchEvent(new Event("change", { bubbles: true, composed: true }));
  };
  const plain = (text) =>
    String(text)
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .trim()
      .toLowerCase();
  const countryNames = (code) => {
    const names = [code];
    for (const language of [
      document.documentElement.lang,
      navigator.language,
      "en",
      "fr",
    ])
      try {
        const name = new Intl.DisplayNames([language], { type: "region" }).of(
          code,
        );
        if (name) names.push(name);
      } catch {
        // Not a language, or not a country: the other names remain.
      }
    return names;
  };
  const choose = (list, wanted) => {
    const known = wanted.filter(Boolean).map(plain);
    const option = Array.from(list.options).find(
      (one) =>
        known.includes(plain(one.value)) || known.includes(plain(one.text)),
    );
    if (!option) return false;
    list.value = option.value;
    list.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
    list.dispatchEvent(new Event("change", { bubbles: true, composed: true }));
    return true;
  };

  Object.defineProperty(globalThis, "__avenForms", {
    value: Object.freeze({
      /** Puts a new password in the field being chosen, and in its confirmation. */
      password(origin, secret) {
        if (location.origin !== origin || !choosing || !shown(choosing))
          return false;
        const fields = secretsIn(around(choosing)).filter(
          (field) =>
            !tokens(field).includes("current-password") && !field.readOnly,
        );
        const from = Math.max(0, fields.indexOf(choosing));
        for (const field of fields.slice(from, from + 2)) put(field, secret);
        return fields.length > 0;
      },
      /** What is typed as the name in the form where a password is chosen. */
      name(origin) {
        if (location.origin !== origin || !choosing) return "";
        return String(nameBefore(around(choosing), choosing)).slice(0, 1024);
      },
      /** Fills the address form the person stopped at. */
      address(origin, address) {
        if (location.origin !== origin || !addressed) return false;
        const parts = addressAround(addressed);
        if (!parts) return false;
        const split = parts.has("line2");
        const values = {
          ...address,
          name: [address.given, address.family].filter(Boolean).join(" "),
          line1: split
            ? address.line1
            : [address.line1, address.line2].filter(Boolean).join(", "),
        };
        let filled = false;
        for (const [part, field] of parts) {
          const value = values[part];
          if (!value) continue;
          if (field instanceof HTMLSelectElement) {
            filled =
              choose(
                field,
                part === "country" ? countryNames(value) : [value],
              ) || filled;
            continue;
          }
          const names = part === "country" ? countryNames(value) : [value];
          const stated = tokens(field);
          put(
            field,
            part === "country" && !stated.includes("country")
              ? (names[1] ?? value)
              : value,
          );
          filled = true;
        }
        return filled;
      },
    }),
    writable: false,
    configurable: false,
  });

  send("ready", {
    asks:
      secretsIn(
        Array.from(document.querySelectorAll("input")).slice(0, MAX_FIELDS),
      ).length > 0,
  });
  const active = document.activeElement;
  if (active && active !== document.body) stopAt(active);
})();
