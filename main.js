// Wisp marketing page: small, dependency-free. No cookies, no analytics,
// no requests of its own.
(() => {
  const root = document.documentElement;
  root.classList.add("js");
  const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // The page glides on mouse-wheel and trackpad scrolls: each frame moves a
  // tenth of the way to where the wheel is heading. Touch, keys, the
  // scrollbar and links scroll the usual way, and this follows them.
  if (!still) {
    let target = window.scrollY;
    let now = target;
    let running = false;
    let last = 0;
    let mine = -1;
    const max = () => root.scrollHeight - window.innerHeight;
    const scrollsItself = (el) => {
      for (; el && el !== document.body && el !== root; el = el.parentElement) {
        const y = getComputedStyle(el).overflowY;
        if ((y === "auto" || y === "scroll") && el.scrollHeight > el.clientHeight) return true;
      }
      return false;
    };
    const step = (t) => {
      if (!running) return;
      const dt = last ? Math.min(t - last, 50) : 1000 / 60;
      last = t;
      now += (target - now) * (1 - Math.pow(0.9, dt / (1000 / 60)));
      if (Math.abs(target - now) < 0.5) now = target;
      mine = now;
      window.scrollTo({ top: now, behavior: "instant" });
      if (now !== target) requestAnimationFrame(step);
      else { running = false; last = 0; }
    };
    window.addEventListener("wheel", (e) => {
      if (e.ctrlKey || Math.abs(e.deltaX) > Math.abs(e.deltaY) || scrollsItself(e.target)) return;
      let dy = e.deltaY;
      if (e.deltaMode === 1) dy *= 40;
      else if (e.deltaMode === 2) dy *= window.innerHeight;
      e.preventDefault();
      if (!running) now = target = window.scrollY;
      target = Math.min(Math.max(target + dy, 0), max());
      if (!running) { running = true; requestAnimationFrame(step); }
    }, { passive: false });
    window.addEventListener("scroll", () => {
      if (running && Math.abs(window.scrollY - mine) > 2) { running = false; last = 0; }
      if (!running) now = target = window.scrollY;
    }, { passive: true });
  }

  // Name the visitor's computer on the main button and its download tile.
  const ua = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.userAgent || "";
  const os = /android|iphone|ipad|ipod/i.test(navigator.userAgent) ? null
    : /mac/i.test(ua) ? "mac"
    : /win/i.test(ua) ? "windows"
    : /linux|x11|cros/i.test(ua) ? "linux"
    : null;
  if (os) {
    const names = { mac: "Mac", windows: "Windows", linux: "Linux" };
    document.querySelectorAll("[data-os-label]").forEach((el) => { el.textContent = `Download for ${names[os]}`; });
    // Its tile links to the newest installer (releases/latest/download/<fixed
    // name>), so the main and header buttons start that download directly.
    const direct = document.querySelector(`[data-platform="${os}"]`).href;
    document.querySelectorAll("[data-os-link]").forEach((el) => { el.href = direct; });
    // Once the computer is known, the header button downloads straight away.
    // The header button keeps the short "Download" and shows the system's logo
    // (taken from its download tile) in place of the arrow.
    const barDl = document.querySelector(".bar-dl");
    const logo = document.querySelector(`[data-platform="${os}"] svg`);
    if (barDl) {
      barDl.href = direct;
      barDl.setAttribute("aria-label", `Download for ${names[os]}`);
      if (logo) {
        const mark = logo.cloneNode(true);
        mark.classList.add("osi");
        barDl.querySelector(".i").replaceWith(mark);
      }
    }
    const tile = document.querySelector(`[data-platform="${os}"]`);
    if (tile) tile.classList.add("mine");
  }

  // Statement: each word lights up as it scrolls through the screen.
  const lit = document.querySelector("[data-lit]");
  if (lit) {
    lit.setAttribute("aria-label", lit.textContent.replace(/\s+/g, " ").trim());
    const spans = [];
    const split = (node) => {
      [...node.childNodes].forEach((child) => {
        if (child.nodeType === Node.TEXT_NODE) {
          const frag = document.createDocumentFragment();
          child.textContent.split(/(\s+)/).forEach((part) => {
            if (!part) return;
            if (/^\s+$/.test(part)) { frag.append(" "); return; }
            const s = document.createElement("span");
            s.className = "w";
            s.setAttribute("aria-hidden", "true");
            s.textContent = part;
            spans.push(s);
            frag.append(s);
          });
          child.replaceWith(frag);
        } else if (child.nodeType === Node.ELEMENT_NODE) {
          split(child);
        }
      });
    };
    split(lit);
    const light = (n) => spans.forEach((s, i) => s.classList.toggle("on", i < n));
    if (still) {
      light(spans.length);
    } else {
      let queued = false;
      const paint = () => {
        queued = false;
        const r = lit.getBoundingClientRect();
        const vh = window.innerHeight;
        const p = (vh * 0.82 - r.top) / (r.height + vh * 0.3);
        light(Math.round(Math.min(1, Math.max(0, p)) * spans.length));
      };
      const ask = () => { if (!queued) { queued = true; requestAnimationFrame(paint); } };
      window.addEventListener("scroll", ask, { passive: true });
      window.addEventListener("resize", ask);
      paint();
    }
  }

  // Sections ease in as they arrive; neighbours follow a beat apart.
  // Every heading, line and block below the hero joins in; items in a row
  // follow each other a beat apart.
  [
    ".scale .fig-c", ".statement .lit", ".look-head > *", "#more > .wrap > .h2", ".how-head > *", ".step",
    ".works-in > *", ".privacy-head > *", ".aside", ".os-grid > div:first-child > *", ".faq-side > *",
    ".faq-panels", ".closing-h", ".platform", ".closing .fine",
  ].forEach((sel) => document.querySelectorAll(sel).forEach((el) => el.classList.add("reveal")));
  const reveals = [...document.querySelectorAll(".reveal, .stagger")];
  reveals.forEach((el) => {
    const kin = [...el.parentElement.children].filter((c) => c.classList.contains("reveal"));
    const i = kin.indexOf(el);
    if (i > 0) el.style.setProperty("--d", `${Math.min(i, 8) * 90}ms`);
  });
  if (still || !("IntersectionObserver" in window)) {
    reveals.forEach((el) => el.classList.add("in"));
  } else {
    const seen = new IntersectionObserver((entries, o) => {
      entries.filter((e) => e.isIntersecting).forEach((e) => {
        e.target.classList.add("in");
        o.unobserve(e.target);
      });
    }, { threshold: 0.12, rootMargin: "0px 0px -8% 0px" });
    reveals.forEach((el) => seen.observe(el));
    // Things near the very bottom can never scroll up far enough to trigger:
    // at the end of the page, show whatever is still waiting.
    const atEnd = () => {
      if (window.innerHeight + window.scrollY < root.scrollHeight - 4) return;
      reveals.forEach((el) => { if (!el.classList.contains("in")) { el.classList.add("in"); seen.unobserve(el); } });
    };
    window.addEventListener("scroll", atEnd, { passive: true });
  }

  // The scale: as it comes up the screen, the marker runs from 0 to 100, the 0
  // empties and the 100% fills. Without motion it shows its final state.
  const scale = document.querySelector(".scale");
  if (scale && !still) {
    const readout = scale.querySelector(".knob b");
    let queued = false;
    const run = () => {
      queued = false;
      const r = scale.getBoundingClientRect(), vh = innerHeight;
      const p = Math.min(Math.max((vh * 0.92 - r.top) / (vh * 0.5), 0), 1);
      const eased = p < 0.5 ? 2 * p * p : 1 - Math.pow(-2 * p + 2, 2) / 2;
      scale.style.setProperty("--p", eased.toFixed(4));
      if (readout) readout.textContent = Math.round(eased * 100) + "%";
    };
    addEventListener("scroll", () => { if (!queued) { queued = true; requestAnimationFrame(run); } }, { passive: true });
    addEventListener("resize", run);
    run();
  } else if (scale) {
    const readout = scale.querySelector(".knob b");
    if (readout) readout.textContent = "100%";
  }

  // The sticky header slides in once the hero's buttons have scrolled away.
  const bar = document.querySelector(".bar");
  const heroCta = document.querySelector(".hero .cta-row");
  if (bar && heroCta && "IntersectionObserver" in window) {
    new IntersectionObserver(([e]) => {
      bar.classList.toggle("on", !e.isIntersecting && e.boundingClientRect.top < 0);
    }).observe(heroCta);
    // Over the dark section the header's ink would vanish: switch to light.
    const darks = [...document.querySelectorAll(".dark")];
    const marks = [...bar.querySelectorAll(".bar-nav a")]
      .map((a) => [a, document.querySelector(a.getAttribute("href"))]).filter(([, sec]) => sec);
    const closingSec = document.querySelector("#download");
    let asked = false;
    const tone = () => {
      asked = false;
      const mid = 12 + bar.offsetHeight / 2;
      bar.classList.toggle("dark", darks.some((d) => { const r = d.getBoundingClientRect(); return r.top <= mid && r.bottom >= mid; }));
      // Mark the section being read (the last one whose top has passed a
      // third of the way down the window).
      let current = null;
      for (const [a, sec] of marks) if (sec.getBoundingClientRect().top <= window.innerHeight / 3) current = a;
      if (current && closingSec.getBoundingClientRect().top <= window.innerHeight / 3) current = null;
      marks.forEach(([a]) => a.classList.toggle("on", a === current));
    };
    window.addEventListener("scroll", () => { if (!asked) { asked = true; requestAnimationFrame(tone); } }, { passive: true });
    tone();
  }

  // See it at work: the screens are a pile of cards pinned mid-screen. As you
  // scroll, the top card tips back and flies off, and the next one rises.
  const stack = document.querySelector(".stack");
  if (stack && !still) {
    const cards = [...stack.querySelectorAll(".show")];
    const roomy = window.matchMedia("(min-width: 901px) and (min-height: 620px)");
    const STEP = 1.05; // screen heights of scrolling per card
    const n = cards.length;
    let on = false;
    let queued = false;

    // Each step, every card grows by 12%
    // (scaling from its bottom edge); the waiting cards sit 15, 20 and 25 px
    // lower; the front card tips back 15 degrees in a 500 px perspective
    // while it rises out of view. The cards move exactly with the scroll.
    const HOLD = 0.25; // screen heights before the first card moves
    let lift = 800;
    const progress = () => {
      const scrolled = -stack.getBoundingClientRect().top / window.innerHeight - HOLD;
      return Math.min(Math.max(scrolled / STEP, 0), n - 1);
    };
    const place = (p) => {
      cards.forEach((card, i) => {
        const d = i - p;
        let t;
        let o = 1;
        let hide = false;
        if (d >= 0) {
          const s = 1 - 0.12 * d;
          const y = 5 * d + 10 * Math.min(d, 1);
          t = `translateY(${y}px) scale(${s})`;
          o = d > 3 ? Math.max(0, 4 - d) : 1;
          hide = d >= 4;
        } else {
          const k = Math.min(-d, 1);
          t = `scale(${1 + 0.12 * k}) perspective(500px) translateY(${-lift * k}px) rotateX(${15 * k}deg)`;
          hide = -d >= 1;
        }
        card.style.transform = t;
        card.style.opacity = o;
        card.style.visibility = hide ? "hidden" : "";
        card.style.zIndex = String(n - i);
      });
    };
    const paint = () => {
      queued = false;
      if (!on) return;
      place(progress());
    };
    const ask = () => { if (!queued) { queued = true; requestAnimationFrame(paint); } };

    const layout = () => {
      on = roomy.matches;
      stack.classList.toggle("stacked", on);
      if (on) {
        stack.style.height = `${window.innerHeight * (1 + HOLD * 2 + STEP * (n - 1))}px`;
        const box = stack.querySelector(".stack-cards");
        lift = (window.innerHeight + box.offsetHeight) / 2 + 36;
      } else {
        stack.style.height = "";
        cards.forEach((c) => { c.style.transform = c.style.opacity = c.style.visibility = c.style.zIndex = ""; });
      }
      if (on) place(progress());
    };
    window.addEventListener("scroll", ask, { passive: true });
    window.addEventListener("resize", layout);
    roomy.addEventListener("change", layout);
    layout();

    // The screen inside a card drifts a few pixels toward the pointer.
    cards.forEach((card) => {
      const art = card.querySelector(".show-art");
      art.addEventListener("pointermove", (e) => {
        if (e.pointerType !== "mouse") return;
        const r = art.getBoundingClientRect();
        art.style.setProperty("--px", `${((e.clientX - r.left) / r.width - 0.5) * -14}px`);
        art.style.setProperty("--py", `${((e.clientY - r.top) / r.height - 0.5) * -10}px`);
      });
      art.addEventListener("pointerleave", () => {
        art.style.removeProperty("--px");
        art.style.removeProperty("--py");
      });
    });
  }

  // The hero window: click the app's own controls to see the screen they open.
  // Boxes are [left, top, width, height] in percent of the window, measured
  // on the real interface at the size the pictures were taken.
  const demo = document.querySelector("[data-demo]");
  if (demo) {
    const stage = demo.closest(".stage");
    const picture = demo.querySelector("img");
    const status = document.querySelector("[data-demo-status]");
    const chips = document.querySelector(".demo-chips");
    const captions = [...document.querySelectorAll(".captions li[data-go]")];
    const side = [
      ["home", "Home", 6.49], ["ask", "Ask Wisp AI", 10.95], ["meetings", "Meetings", 15.41],
      ["actions", "Actions", 19.86], ["prepare", "Prepare", 24.32], ["memory", "What Wisp knows", 28.78],
    ].map(([go, label, top]) => ({ go, label, box: [0.89, top, 20.27, 4.32] }));
    side.push({ go: "search", label: "Search", box: [18.66, 1.35, 2.5, 3.78] });
    const meeting = [
      { go: "summary", label: "Summary", box: [25.71, 22.4, 9.2, 4.32] },
      { go: "notes", label: "Notes", box: [35.45, 22.4, 7.22, 4.32] },
      { go: "transcript", label: "Transcript", box: [43.21, 22.4, 9.58, 4.32], cue: true },
      { go: "todos", label: "Actions in this meeting", box: [53.32, 22.4, 9.33, 4.32] },
      { go: "meetings", label: "Back to meetings", box: [23.57, 1.08, 2.86, 4.32] },
      { go: "redo", label: "More: write the summary as another meeting type", box: [87.3, 1.08, 2.9, 4.32] },
      { go: "export", label: "Export", box: [90.53, 1.08, 8.04, 4.32] },
    ];
    const close = [{ go: "summary", label: "Close and go back to the summary", box: [0, 0, 100, 100], all: true }];
    const open = (box) => [{ go: "summary", label: "Open Launch plan sync", box }];
    const screens = {
      summary: { file: "summary-sources", name: "Summary", says: "A meeting in Wisp: the summary, decisions and to-dos written after the call", hits: [side, meeting] },
      transcript: { file: "transcript", name: "Transcript", says: "The meeting's transcript in Wisp, with each speaker named and a translation under the original", hits: [side, meeting] },
      notes: { file: "notes", name: "Notes", says: "Your own notes for the meeting in Wisp", hits: [side, meeting] },
      todos: { file: "meeting-actions", name: "To-dos", says: "The to-dos from this meeting in Wisp", hits: [side, meeting] },
      home: { file: "home", name: "Home", says: "Wisp's home screen: what is coming up and recent meetings", hits: [side, open([30, 47.2, 62.14, 8.18])] },
      ask: { file: "ask", name: "Ask", says: "Ask Wisp AI answering a question with the lines it came from", hits: [side] },
      meetings: { file: "meetings", name: "Meetings", says: "The list of meetings in Wisp", hits: [side, open([29.73, 31.35, 62.68, 6.08])] },
      actions: { file: "actions", name: "Actions", says: "Every to-do from every meeting, in one list", hits: [side] },
      prepare: { file: "prepare", name: "Prepare", says: "A brief for the next meeting, built from past ones", hits: [side] },
      memory: { file: "memory", name: "What Wisp knows", says: "What Wisp knows: people, companies and words from your meetings", hits: [side] },
      search: { file: "search", name: "Search", says: "Search results across every meeting in Wisp", hits: [side] },
      export: { file: "export", name: "Export", says: "The export dialog in Wisp", hits: [close] },
      redo: { file: "redo", name: "Meeting types", says: "Choosing the meeting type for a summary in Wisp", hits: [close] },
    };
    const src = (id) => `assets/shots/${screens[id].file}.png`;
    const loaded = {};
    const load = (id) =>
      (loaded[id] ??= new Promise((done) => {
        const im = new Image();
        im.onload = im.onerror = () => done();
        im.src = src(id);
      }));
    let current = "summary";
    let wanted = "summary";

    const draw = () => {
      demo.querySelectorAll(".hit").forEach((b) => b.remove());
      screens[current].hits.flat().forEach((h) => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "hit" + (h.all ? " all" : "") + (h.cue ? " cue" : "");
        b.setAttribute("aria-label", h.label);
        if (h.go === current) b.setAttribute("aria-current", "true");
        [b.style.left, b.style.top, b.style.width, b.style.height] = h.box.map((n) => n + "%");
        b.addEventListener("click", () => {
          stopTour();
          show(h.go, true);
        });
        demo.append(b);
      });
      captions.forEach((li) => li.classList.toggle("on", li.dataset.go === current));
      chips.querySelectorAll(".chip").forEach((c) => c.setAttribute("aria-pressed", c.dataset.go === current ? "true" : "false"));
    };
    const show = async (id, keepFocus) => {
      stage.classList.add("used");
      wanted = id;
      const slow = setTimeout(() => demo.classList.add("loading"), 120);
      await load(id);
      clearTimeout(slow);
      if (wanted !== id) return;
      demo.classList.remove("loading");
      current = id;
      picture.src = src(id);
      picture.alt = screens[id].says;
      status.textContent = `Showing: ${screens[id].name}`;
      draw();
      // Keep the keyboard where it was: on the control that now shows as chosen.
      if (keepFocus) (demo.querySelector('.hit[aria-current="true"]') || demo.querySelector(".hit"))?.focus({ preventScroll: true });
    };

    ["summary", "transcript", "notes", "todos", "home", "ask", "actions", "prepare", "memory", "search"].forEach((id) => {
      const c = document.createElement("button");
      c.type = "button";
      c.className = "chip";
      c.dataset.go = id;
      c.textContent = screens[id].name;
      c.addEventListener("click", () => {
        stopTour();
        show(id);
      });
      chips.append(c);
    });
    captions.forEach((li) => {
      li.tabIndex = 0;
      li.setAttribute("role", "button");
      const go = () => {
        stopTour();
        show(li.dataset.go);
        const box = demo.getBoundingClientRect();
        if (box.top < 0) demo.scrollIntoView({ behavior: still ? "auto" : "smooth", block: "start" });
      };
      li.addEventListener("click", go);
      li.addEventListener("keydown", (e) => {
        if (e.key !== "Enter" && e.key !== " ") return;
        e.preventDefault();
        go();
      });
    });
    // Fetch the other screens once someone shows interest, so clicks feel instant.
    const warm = () => Object.keys(screens).forEach(load);
    stage.addEventListener("pointerenter", warm, { once: true });
    stage.addEventListener("focusin", warm, { once: true });
    stage.addEventListener("touchstart", warm, { once: true, passive: true });
    // Until someone takes over, the window plays the three captions in turn
    // while it is on screen.
    const captionList = document.querySelector(".captions");
    let touring = !still && captions.length > 1;
    function stopTour() {
      touring = false;
      captionList.classList.remove("auto");
    }
    captions.forEach((li, i) =>
      li.addEventListener("animationend", (e) => {
        if (!touring || e.animationName !== "cap-bar") return;
        show(captions[(i + 1) % captions.length].dataset.go);
      }),
    );
    if (touring && "IntersectionObserver" in window) {
      new IntersectionObserver(
        ([entry]) => {
          if (!touring) return;
          if (entry.isIntersecting) warm();
          captionList.classList.toggle("auto", entry.isIntersecting);
        },
        { threshold: 0.4 },
      ).observe(stage);
    }
    draw();
  }

  // Good to know: one topic at a time. Until someone picks a topic, the
  // section moves on by itself while it is on screen (and waits while the
  // pointer or the keyboard is inside it).
  const tabs = [...document.querySelectorAll(".faq-tab")];
  const faqBox = document.querySelector(".faq-box");
  const pick = (tab, focus) => {
    tabs.forEach((t) => {
      const on = t === tab;
      t.setAttribute("aria-selected", on ? "true" : "false");
      t.tabIndex = on ? 0 : -1;
      document.getElementById(t.getAttribute("aria-controls")).classList.toggle("on", on);
    });
    if (focus) tab.focus();
  };
  let touring = !still && tabs.length > 1;
  const stopTour = () => {
    touring = false;
    faqBox.classList.remove("auto");
  };
  tabs.forEach((tab, i) => {
    tab.addEventListener("click", () => {
      stopTour();
      pick(tab);
    });
    tab.addEventListener("keydown", (e) => {
      const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key];
      if (!step) return;
      e.preventDefault();
      stopTour();
      pick(tabs[(i + step + tabs.length) % tabs.length], true);
    });
    // The line under the chosen topic has run out: on to the next one.
    tab.addEventListener("animationend", (e) => {
      if (touring && e.animationName === "faq-bar") pick(tabs[(i + 1) % tabs.length]);
    });
  });
  if (touring && "IntersectionObserver" in window) {
    new IntersectionObserver(
      ([entry]) => touring && faqBox.classList.toggle("auto", entry.isIntersecting),
      { threshold: 0.35 },
    ).observe(faqBox);
  }
})();
