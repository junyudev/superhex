// VoiceBuddy's page: Buddy, the scenes it plays, and the bits around them.
// Plain script so the page also opens straight from disk.
(() => {
  "use strict";

  const zh = document.documentElement.lang.startsWith("zh");
  const T = (value) => (typeof value === "string" ? value : value[zh ? "zh" : "en"]);
  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const CANCEL = Symbol("cancel");
  const el = (tag, className, text) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  };

  /* ---------- Language, header ---------- */

  document.addEventListener("click", (event) => {
    if (!event.target.closest("[data-switch-lang]")) return;
    const next = zh ? "en" : "zh";
    try {
      localStorage.setItem("lang", next);
      sessionStorage.setItem("scroll", String(scrollY));
    } catch {}
    const url = new URL(location.href);
    url.searchParams.set("lang", next);
    location.replace(url);
  });
  try {
    const kept = sessionStorage.getItem("scroll");
    if (kept) {
      sessionStorage.removeItem("scroll");
      requestAnimationFrame(() => scrollTo({ top: Number(kept), behavior: "instant" }));
    }
  } catch {}
  // A link straight to a section lands on it, whatever is still animating above.
  if (location.hash.length > 1) {
    const target = document.getElementById(location.hash.slice(1));
    if (target) requestAnimationFrame(() => target.scrollIntoView({ behavior: "instant", block: "start" }));
  }
  const top = $(".top");
  const onScroll = () => top.classList.toggle("scrolled", scrollY > 20);
  addEventListener("scroll", onScroll, { passive: true });
  onScroll();

  /* ---------- Sound: tiny synthesized cues, only after a gesture ---------- */

  const Sound = {
    ctx: null,
    allowed: false,
    muted: (() => {
      try { return localStorage.getItem("vb-muted") === "1"; } catch { return false; }
    })(),
    get() {
      if (this.muted || !this.allowed) return null;
      if (!this.ctx) {
        const Ctx = window.AudioContext || window.webkitAudioContext;
        if (!Ctx) return null;
        try { this.ctx = new Ctx(); } catch { return null; }
      }
      if (this.ctx.state === "suspended") this.ctx.resume();
      return this.ctx;
    },
    tone(freq, dur, { type = "sine", gain = 0.05, at = 0, to } = {}) {
      const ctx = this.get();
      if (!ctx) return;
      const t = ctx.currentTime + at;
      const osc = ctx.createOscillator();
      const amp = ctx.createGain();
      osc.type = type;
      osc.frequency.setValueAtTime(freq, t);
      if (to) osc.frequency.exponentialRampToValueAtTime(to, t + dur);
      amp.gain.setValueAtTime(0.0001, t);
      amp.gain.exponentialRampToValueAtTime(gain, t + 0.012);
      amp.gain.exponentialRampToValueAtTime(0.0001, t + dur);
      osc.connect(amp).connect(ctx.destination);
      osc.start(t);
      osc.stop(t + dur + 0.05);
    },
    noise(dur, { freq = 1500, q = 0.9, gain = 0.3, at = 0, sweep } = {}) {
      const ctx = this.get();
      if (!ctx) return;
      const t = ctx.currentTime + at;
      const buffer = ctx.createBuffer(1, Math.ceil(ctx.sampleRate * dur), ctx.sampleRate);
      const data = buffer.getChannelData(0);
      for (let i = 0; i < data.length; i++) data[i] = (Math.random() * 2 - 1) * (1 - i / data.length) ** 2;
      const src = ctx.createBufferSource();
      const filter = ctx.createBiquadFilter();
      const amp = ctx.createGain();
      src.buffer = buffer;
      filter.type = "bandpass";
      filter.frequency.setValueAtTime(freq, t);
      if (sweep) filter.frequency.exponentialRampToValueAtTime(sweep, t + dur);
      filter.Q.value = q;
      amp.gain.setValueAtTime(gain, t);
      src.connect(filter).connect(amp).connect(ctx.destination);
      src.start(t);
    },
    key() { this.noise(0.05, { freq: 3200, q: 1.5, gain: 0.12 }); this.tone(140, 0.08, { gain: 0.04, type: "triangle" }); },
    // A real finger snap (snaps.js), a different one each time; a synthesized click until they decode.
    snaps: null,
    next: 0,
    load() {
      const ctx = this.get();
      if (!ctx || this.snaps || !window.VB_SNAPS) return;
      this.snaps = [];
      window.VB_SNAPS.forEach((uri) => {
        fetch(uri)
          .then((response) => response.arrayBuffer())
          .then((data) => ctx.decodeAudioData(data))
          .then((buffer) => this.snaps.push(buffer))
          .catch(() => {});
      });
    },
    snap() {
      const ctx = this.get();
      if (!ctx) return;
      this.load();
      const buffer = this.snaps && this.snaps[this.next++ % Math.max(this.snaps.length, 1)];
      if (!buffer) {
        this.noise(0.06, { freq: 2800, q: 1.2, gain: 0.45 });
        return;
      }
      const src = ctx.createBufferSource();
      const amp = ctx.createGain();
      src.buffer = buffer;
      src.playbackRate.value = 0.97 + Math.random() * 0.06;
      amp.gain.value = 0.9;
      src.connect(amp).connect(ctx.destination);
      src.start();
    },
    name() { this.tone(1318, 0.14, { gain: 0.035, type: "triangle" }); this.tone(1760, 0.2, { gain: 0.03, type: "triangle", at: 0.07 }); },
    think() { this.noise(0.5, { freq: 500, q: 0.6, gain: 0.05, sweep: 2600 }); },
    done() { [659, 880, 1318].forEach((f, i) => this.tone(f, 0.35, { gain: 0.035, at: i * 0.07 })); },
    save() { this.tone(523, 0.15, { gain: 0.04 }); this.tone(784, 0.3, { gain: 0.04, at: 0.08 }); },
    remove() { this.tone(392, 0.2, { gain: 0.04, to: 260 }); },
  };
  const unlock = () => {
    Sound.allowed = true;
    Sound.load();
  };
  addEventListener("pointerdown", unlock, { capture: true });
  addEventListener("keydown", unlock, { capture: true });
  const soundButton = $("[data-sound]");
  const paintSound = () => soundButton.classList.toggle("muted", Sound.muted);
  soundButton.addEventListener("click", () => {
    Sound.muted = !Sound.muted;
    try { localStorage.setItem("vb-muted", Sound.muted ? "1" : "0"); } catch {}
    paintSound();
  });
  paintSound();

  /* ---------- Motes: words dissolve into Buddy and flow back out ---------- */

  const Motes = (() => {
    const canvas = $(".motes");
    const ctx = canvas.getContext("2d");
    let dpr = 1;
    let list = [];
    let running = false;
    const resize = () => {
      dpr = Math.min(devicePixelRatio || 1, 2);
      canvas.width = innerWidth * dpr;
      canvas.height = innerHeight * dpr;
    };
    resize();
    addEventListener("resize", resize);
    const ease = (p) => (p < 0.5 ? 4 * p * p * p : 1 - (-2 * p + 2) ** 3 / 2);
    const frame = (now) => {
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, innerWidth, innerHeight);
      ctx.globalCompositeOperation = "lighter";
      list = list.filter((m) => now < m.t0 + m.dur);
      for (const m of list) {
        const raw = (now - m.t0) / m.dur;
        if (raw < 0) continue;
        const p = ease(raw);
        const u = 1 - p;
        const x = u * u * m.x0 + 2 * u * p * m.cx + p * p * m.x1;
        const y = u * u * m.y0 + 2 * u * p * m.cy + p * p * m.y1;
        const alpha = Math.sin(Math.PI * Math.min(raw * 1.15, 1)) * m.a;
        ctx.globalAlpha = alpha;
        ctx.fillStyle = m.color;
        ctx.beginPath();
        ctx.arc(x, y, m.r * (0.6 + 0.4 * Math.sin(Math.PI * raw)), 0, Math.PI * 2);
        ctx.fill();
      }
      if (list.length) requestAnimationFrame(frame);
      else {
        running = false;
        ctx.clearRect(0, 0, innerWidth, innerHeight);
      }
    };
    const kick = () => {
      if (!running) {
        running = true;
        requestAnimationFrame(frame);
      }
    };
    const add = (x0, y0, x1, y1, { color, delay = 0, dur = 900, r = 1.8 }) => {
      const mx = (x0 + x1) / 2;
      const my = (y0 + y1) / 2;
      const bend = (Math.random() - 0.5) * Math.hypot(x1 - x0, y1 - y0) * 0.7;
      list.push({
        x0, y0, x1, y1,
        cx: mx + bend, cy: my - Math.abs(bend) * 0.6 - 30,
        t0: performance.now() + delay, dur: dur * (0.75 + Math.random() * 0.5),
        r: r * (0.6 + Math.random() * 0.9), a: 0.55 + Math.random() * 0.45, color,
      });
    };
    const palette = ["#b8c6ff", "#ffb3e1", "#ffffff", "#8fa6ff"];
    return {
      // From a box to a point (a word into Buddy).
      intoPoint(rect, to, { count, delay = 0, colors = palette } = {}) {
        if (reduced || !rect.width) return;
        const n = count ?? Math.max(4, Math.min(36, Math.round(rect.width / 5)));
        for (let i = 0; i < n; i++) {
          add(rect.left + Math.random() * rect.width, rect.top + Math.random() * rect.height, to.x + (Math.random() - 0.5) * 24, to.y + (Math.random() - 0.5) * 24,
            { color: colors[i % colors.length], delay: delay + Math.random() * 160, dur: 820 });
        }
        kick();
      },
      // From a point to a box (a new word out of Buddy).
      outOfPoint(from, rect, { count = 4, delay = 0, colors = palette } = {}) {
        if (reduced || !rect.width) return;
        for (let i = 0; i < count; i++) {
          add(from.x + (Math.random() - 0.5) * 30, from.y + (Math.random() - 0.5) * 30, rect.left + Math.random() * rect.width, rect.top + rect.height * (0.3 + Math.random() * 0.5),
            { color: colors[i % colors.length], delay, dur: 760 });
        }
        kick();
      },
    };
  })();

  const centerOf = (node, yAt = 0.5) => {
    const r = node.getBoundingClientRect();
    return { x: r.left + r.width / 2, y: r.top + r.height * yAt };
  };

  /* ---------- Buddy ---------- */

  let buddies = 0;
  const art = $("#buddy-art").innerHTML;
  function mountBuddy(host) {
    const n = ++buddies;
    host.innerHTML = art.replace(/vb-/g, `vb${n}-`);
    const svg = $("svg", host);
    const lag = `${-Math.random() * 5}s`;
    $$(".buddy__eye", svg).forEach((eye) => (eye.style.animationDelay = lag));
    $(".buddy__body", svg).style.animationDelay = `${-Math.random() * 5}s`;
    return {
      svg,
      state(name) { svg.dataset.state = name; },
      // The visor's middle, where words go in and come out.
      mouth() { return centerOf(svg, 0.66); },
    };
  }

  /* ---------- A stage: HUD, where the text lands, and a Buddy ---------- */

  const WORDS = {
    listening: { zh: "聆听中", en: "Listening" },
    buddy: { zh: "✧ Buddy 在改", en: "✧ Buddy is on it" },
    done: { zh: "已打出 ✓", en: "Typed ✓" },
    proposal: { zh: "✧ 规则提案", en: "✧ Rule proposal" },
    dictation: { zh: "普通听写", en: "Dictation" },
  };

  class Stage {
    constructor(root, buddyHost) {
      this.root = root;
      this.hud = $("[data-hud]", root);
      this.track = $("[data-track]", root);
      this.stateTag = $("[data-state]", root);
      this.composer = $("[data-composer]", root);
      this.out = $("[data-out]", root);
      this.where = $$("[data-where]", root.closest("[data-player]") || root);
      this.chips = $("[data-chips]", root);
      this.buddy = mountBuddy(buddyHost || $("[data-buddy]", root));
      this.gen = 0;
    }
    cancel() { this.gen++; }
    session() {
      const gen = ++this.gen;
      const wait = (ms) => new Promise((resolve, reject) => setTimeout(() => (gen === this.gen ? resolve() : reject(CANCEL)), reduced ? Math.min(ms, 60) : ms));
      return { wait, live: () => gen === this.gen };
    }
    say(text, cls = "") {
      this.stateTag.textContent = text;
      this.stateTag.className = `hud__state ${cls}`;
    }
    clear() {
      this.hud.classList.remove("show", "listening", "spike");
      this.composer.classList.remove("show");
      this.track.textContent = "";
      this.out.textContent = "";
      if (this.chips) this.chips.textContent = "";
      this.buddy.state("idle");
    }
    chip(html) {
      if (!this.chips) return;
      const host = this.chips.getBoundingClientRect();
      const hud = this.hud.getBoundingClientRect();
      const chip = el("span", "chip");
      chip.innerHTML = html;
      chip.style.top = `${hud.top - host.top - 40}px`;
      this.chips.append(chip);
      // Toward the HUD's end, but never past the window's edges.
      const half = chip.offsetWidth / 2 + 12;
      const left = hud.left - host.left + hud.width * 0.72;
      chip.style.left = `${Math.max(half - host.left, Math.min(left, innerWidth - host.left - half))}px`;
      requestAnimationFrame(() => chip.classList.add("show"));
      setTimeout(() => chip.classList.remove("show"), 2600);
      setTimeout(() => chip.remove(), 3200);
    }
    // Types the spoken segments into the HUD and returns their spans.
    // [kind, text]: s speech, n “Buddy, …”, t a saved rule's trigger, c a sound, q a quote naming Buddy.
    async listen(segs, wait, scene = {}) {
      this.track.textContent = "";
      this.hud.classList.add("show", "listening");
      this.say(T(WORDS.listening));
      this.buddy.state("listening");
      const spans = [];
      const pace = (ch) => (/[，。！？、；：,.!?;:]/.test(ch) ? (zh ? 170 : 110) : zh ? 82 : 30);
      for (const [kind, text] of segs) {
        if (kind === "c") {
          const sound = el("span", "w w--sound", text);
          this.track.append(sound);
          spans.push(sound);
          this.hud.classList.add("spike");
          Sound.snap();
          await wait(260);
          this.hud.classList.remove("spike");
          await wait(320);
          continue;
        }
        const parts = [];
        if (kind === "n") {
          const match = text.match(/^(Hey Buddy|Buddy)[，,]?\s?/);
          if (match) parts.push(["name", match[0]], ["aside", text.slice(match[0].length)]);
          else parts.push(["aside", text]);
        } else parts.push([kind === "t" ? "trigger" : "speech", text]);
        for (const [part, words] of parts) {
          const span = el("span", `w w--${part}`);
          this.track.append(span);
          spans.push(span);
          for (const ch of words) {
            span.textContent += ch;
            await wait(part === "name" ? 60 : pace(ch));
          }
          if (part === "name") {
            this.buddy.state("named");
            Sound.name();
            await wait(260);
            this.buddy.state("listening");
          }
          if (part === "trigger" && scene.chip) this.chip(T(scene.chip));
          if (kind === "q" && scene.chip) this.chip(T(scene.chip));
        }
      }
      return spans;
    }
    // Buddy takes the words in.
    swallow(spans) {
      const mouth = this.buddy.mouth();
      for (const span of spans) {
        Motes.intoPoint(span.getBoundingClientRect(), mouth);
        span.classList.add("gone");
      }
    }
    // The finished text, token by token, out of Buddy (or from `source(i)`).
    async write(text, wait, { source, stagger } = {}) {
      this.out.textContent = "";
      const tokens = zh ? [...text.matchAll(/\[[^\]]+\]|\n|./gsu)].map((m) => m[0]) : [...text.matchAll(/\[[^\]]+\]|\n|\S+\s*|\s+/g)].map((m) => m[0]);
      const spans = tokens.map((token) => {
        const span = el("span", `c${/^\[.+\]$/.test(token) ? " mark" : ""}`, token);
        this.out.append(span);
        return span;
      });
      const step = stagger ?? (zh ? 34 : 55);
      const mouth = this.buddy.mouth();
      spans.forEach((span, i) => {
        const from = source ? source(i, tokens[i]) : mouth;
        if (from && tokens[i].trim()) Motes.outOfPoint(from, span.getBoundingClientRect(), { count: span.classList.contains("mark") ? 14 : 3, delay: i * step });
        setTimeout(() => span.classList.add("in"), reduced ? 0 : i * step + 420);
      });
      await wait(spans.length * step + 500);
      return spans;
    }
    // A whole recording: listen, let go, rewrite (or not), land.
    async play(scene, { wait }) {
      this.clear();
      const where = T(scene.where || "");
      this.where.forEach((node) => (node.textContent = where));
      await wait(200);
      const spans = await this.listen(T(scene.segs), wait, scene);
      await wait(420);
      this.hud.classList.remove("listening");
      if (scene.mode === "dictate") {
        this.say(T(WORDS.dictation));
        this.buddy.state("idle");
        await wait(300);
        this.composer.classList.add("show");
        await this.write(T(scene.out), wait, { stagger: zh ? 14 : 22, source: () => null });
        this.say(T(WORDS.done), "done");
        await wait(1100);
        this.hud.classList.remove("show");
        return;
      }
      this.buddy.state("thinking");
      this.say(T(scene.mode === "review" ? WORDS.proposal : WORDS.buddy), "buddy-on");
      Sound.think();
      await wait(650);
      this.swallow(spans);
      await wait(800);
      if (scene.mode === "review") return;
      this.composer.classList.add("show");
      await wait(160);
      await this.write(T(scene.out), wait);
      this.buddy.state("happy");
      this.say(T(WORDS.done), "done");
      Sound.done();
      await wait(1100);
      this.hud.classList.remove("show");
      await wait(300);
      this.buddy.state("idle");
    }
  }

  /* ---------- Scenes ---------- */

  const HERO = [
    {
      where: { zh: "微信 · 同事群", en: "Slack · #team" },
      segs: {
        zh: [["s", "明天我晚十分钟到。"], ["n", "Buddy，帮我用英语跟同事说，口气轻松一点。"]],
        en: [["s", "I'll be ten minutes late tomorrow. "], ["n", "Buddy, make that polite and put it in Japanese."]],
      },
      out: { zh: "Running about 10 minutes late tomorrow — see you soon!", en: "明日は10分ほど遅れます。申し訳ありません。" },
    },
    {
      where: { zh: "企业微信 · 甲方对接群", en: "Slack · Acme (client)" },
      segs: {
        zh: [["s", "第五版了还改？周五晚上十点才说，早干嘛去了！要改就一次性说清楚，周一之前别想要。"], ["t", "消消气。"]],
        en: [["s", "A fifth round of changes? At ten on a Friday night? Where was this last week! Send me everything at once, and you’ll get it Monday, not before. "], ["t", "Buddy, chill."]],
      },
      chip: { zh: "规则 <b>「消消气」</b> → 改客气，要求不变", en: "Rule <b>“Buddy, chill”</b> → polite, same ask" },
      out: { zh: "这已经是第五版了，周五晚上十点才收到新的修改意见，时间上确实有些紧张。以后麻烦尽量提前告知，如果还需要修改，也请一次性把修改要求说清楚。周一之前没办法交付，还请理解。", en: "Since it’s already 10 on Friday night, could you send me all the changes in one go? I’ll get everything back to you on Monday. In the future, it would be helpful to get feedback a little earlier." },
    },
    {
      where: { zh: "备忘录", en: "Notes" },
      segs: {
        zh: [["s", "一、二、三，"], ["c", "🫰 响指"], ["s", "四、五。"], ["n", "Buddy，把打响指的地方标成方括号响指。"]],
        en: [["s", "One, two, three, "], ["c", "🫰 snap"], ["s", "four, five. "], ["n", "Buddy, mark the snap as [snap]."]],
      },
      out: { zh: "1、2、3、[响指]、4、5", en: "1, 2, 3, [snap], 4, 5" },
    },
  ];

  const PLAYER = [
    {
      tab: { zh: "事后补一句", en: "Ask after" },
      where: { zh: "Linear · 新建任务", en: "Linear · New issue" },
      segs: {
        zh: [["s", "帮我检查一下代码，修复这个问题，然后提交。"], ["n", "Buddy，写成一个待办标题。"]],
        en: [["s", "Check the code, fix this bug, and then commit. "], ["n", "Buddy, turn that into a to-do title."]],
      },
      out: { zh: "[待办] 检查代码并修复问题", en: "[To-do] Review the code and fix the bug" },
      note: { zh: "要求放在最后，前面的话就是它要处理的内容。", en: "The ask comes last; everything before it is what Buddy works on." },
    },
    {
      tab: { zh: "先定规矩", en: "Set it up first" },
      where: { zh: "Notion · 周会", en: "Notion · Weekly sync" },
      segs: {
        zh: [["n", "Buddy，下面按会议纪要写。"], ["s", "今天定了三件事：周五发版，下周补测试，灰度先开百分之十。"]],
        en: [["n", "Buddy, write this up as meeting notes. "], ["s", "We agreed on three things: ship Friday, add tests next week, start the rollout at ten percent."]],
      },
      out: { zh: "会议纪要\n1. 周五发版\n2. 下周补测试\n3. 灰度先开 10%", en: "Meeting notes\n1. Ship on Friday\n2. Add tests next week\n3. Start the rollout at 10%" },
      note: { zh: "先说要求也行，后面的话照着这个格式出来。", en: "Or say the ask first, and what follows comes out in that shape." },
    },
    {
      tab: { zh: "中途改口", en: "Change your mind" },
      where: { zh: "日历 · 新建日程", en: "Calendar · New event" },
      segs: {
        zh: [["s", "周三下午三点和设计团队过一下首页，"], ["n", "Buddy，不对，改到周四上午十点。"]],
        en: [["s", "Homepage review with design, Wednesday at 3 p.m. "], ["n", "Buddy, actually make it Thursday at 10."]],
      },
      out: { zh: "周四上午十点和设计团队过一下首页。", en: "Homepage review with design, Thursday at 10 a.m." },
      note: { zh: "后说的算，改口的过程不会留在输入框里。", en: "The last word wins, and the back-and-forth never reaches the field." },
    },
    {
      tab: { zh: "引用不当真", en: "Quotes stay quotes" },
      where: { zh: "微信 · 小林", en: "Messages · Sam" },
      mode: "dictate",
      segs: {
        zh: [["q", "他跟我说：“Buddy，把这段话翻成英文。”结果什么都没翻。"]],
        en: [["q", "He told me, “Buddy, translate this into English,” and nothing got translated."]],
      },
      chip: { zh: "引用，不是在叫 Buddy", en: "A quote, not a call" },
      out: { zh: "他跟我说：“Buddy，把这段话翻成英文。”结果什么都没翻。", en: "He told me, “Buddy, translate this into English,” and nothing got translated." },
      note: { zh: "提到 Buddy、引用口令、举例子，都照原话打。", en: "Mentioning Buddy, quoting a command or giving an example is typed as said." },
    },
  ];

  /* ---------- Hero ---------- */

  (() => {
    const root = $('[data-stage="hero"]');
    const stage = new Stage($(".hero__show", root), $(".hero__buddy", root));
    const key = $("[data-key]", root);
    const dots = $$("[data-dots] i", root);
    let next = 0;
    let touched = false;
    const play = async () => {
      const index = next;
      next = (next + 1) % HERO.length;
      dots.forEach((dot, i) => dot.classList.toggle("on", i === index));
      const run = stage.session();
      root.dataset.live = "";
      key.classList.add("down");
      Sound.key();
      setTimeout(() => key.classList.remove("down"), 160);
      try {
        await stage.play(HERO[index], run);
        await run.wait(1800);
        delete root.dataset.live;
        await run.wait(3200);
        if (!touched && inView) play();
      } catch (error) {
        if (error !== CANCEL) throw error;
      }
    };
    let inView = true;
    new IntersectionObserver(([entry]) => (inView = entry.isIntersecting), { threshold: 0.3 }).observe(root);
    const press = () => {
      touched = true;
      play();
    };
    key.addEventListener("click", press);
    stage.buddy.svg.addEventListener("click", press);
    addEventListener("keydown", (event) => {
      if (event.repeat || (event.key !== "Alt" && event.code !== "Space") || event.target.closest("input, textarea")) return;
      if (root.getBoundingClientRect().bottom < 200) return;
      event.preventDefault();
      press();
    });
    // One silent run to show what the key does.
    setTimeout(() => { if (!touched) play(); }, new URLSearchParams(location.search).has("still") ? 1e9 : 1200);
  })();

  /* ---------- Scene player ---------- */

  (() => {
    const player = $("[data-player]");
    const stage = new Stage($('[data-stage="player"]', player));
    const tabs = $("[data-tabs]", player);
    const note = $("[data-note]", player);
    let current = 0;
    let auto = true;
    let visible = false;
    const buttons = PLAYER.map((scene, i) => {
      const button = el("button", "tab", T(scene.tab));
      button.type = "button";
      button.setAttribute("role", "tab");
      button.addEventListener("click", () => {
        auto = false;
        show(i);
      });
      tabs.append(button);
      return button;
    });
    const show = async (i) => {
      current = i;
      buttons.forEach((button, j) => button.setAttribute("aria-selected", String(i === j)));
      note.style.opacity = 0;
      const run = stage.session();
      try {
        await stage.play(PLAYER[i], run);
        note.textContent = T(PLAYER[i].note);
        note.style.opacity = 1;
        await run.wait(3200);
        if (auto && visible) show((current + 1) % PLAYER.length);
      } catch (error) {
        if (error !== CANCEL) throw error;
      }
    };
    new IntersectionObserver(([entry]) => {
      const was = visible;
      visible = entry.isIntersecting;
      if (visible && !was && !stage.started) {
        stage.started = true;
        show(0);
      } else if (visible && !was && auto) show(current);
    }, { threshold: 0.45 }).observe(player);
  })();

  /* ---------- Snaps: each sound lands where it happened ---------- */

  (() => {
    const box = $("[data-snaps]");
    const wave = $("[data-wave]", box);
    const aside = $("[data-aside]", box);
    const out = $("[data-snaps-out]", box);
    const snapsAfter = new Set([4, 7, 11]);
    const sequence = [];
    for (let n = 1; n <= 12; n++) {
      sequence.push({ kind: "num", n });
      if (snapsAfter.has(n)) sequence.push({ kind: "snap" });
    }
    const items = [];
    wave.textContent = "";
    for (const item of sequence) {
      const bars = [];
      // A snap is one sharp spike and its short ring.
      const count = item.kind === "snap" ? 2 : 5;
      for (let i = 0; i < count; i++) {
        const bar = el("i", `bar${item.kind === "snap" ? " snap" : ""}`);
        bar.dataset.h = item.kind === "snap" ? String(i ? 58 : 100) : String(22 + Math.round(Math.sin((i + 1) * 1.3 + item.n) ** 2 * 46));
        wave.append(bar);
        bars.push(bar);
      }
      let label = null;
      if (item.kind === "num") {
        label = el("span", "num");
        label.append(el("span", "", String(item.n)));
        bars[2].after(label);
      }
      for (let i = 0; i < 2; i++) wave.append(el("i", "bar"));
      items.push({ ...item, bars, label });
    }
    let gen = 0;
    const play = async () => {
      const mine = ++gen;
      const wait = (ms) => new Promise((resolve, reject) => setTimeout(() => (mine === gen ? resolve() : reject(CANCEL)), reduced ? 30 : ms));
      try {
        $$(".bar", wave).forEach((bar) => { bar.classList.remove("lit"); bar.style.height = "8%"; });
        $$(".num", wave).forEach((num) => num.classList.remove("lit"));
        aside.textContent = "";
        out.textContent = "";
        for (const item of items) {
          for (const bar of item.bars) {
            bar.classList.add("lit");
            bar.style.height = `${bar.dataset.h}%`;
            await wait(item.kind === "snap" ? 16 : 46);
          }
          if (item.kind === "snap") Sound.snap();
          else item.label.classList.add("lit");
          await wait(item.kind === "snap" ? 240 : 150);
        }
        await wait(450);
        const text = zh ? "Buddy，把打响指的地方都标成方括号响指。" : "Buddy, mark each snap as [snap].";
        const name = el("span", "w w--name");
        const rest = el("span", "w w--aside");
        aside.append(name, rest);
        const split = text.indexOf(zh ? "，" : ",") + 1;
        for (const ch of text.slice(0, split)) { name.textContent += ch; await wait(60); }
        Sound.name();
        for (const ch of text.slice(split)) { rest.textContent += ch; await wait(zh ? 70 : 28); }
        await wait(500);
        // Each number comes from its label, each mark from its snap.
        const tokens = [];
        items.forEach((item, i) => {
          if (i) tokens.push({ text: zh ? "、" : ", " });
          tokens.push(item.kind === "snap" ? { text: zh ? "[响指]" : "[snap]", from: item.bars[0], mark: true } : { text: String(item.n), from: item.label });
        });
        const spans = tokens.map((token) => {
          const span = el("span", `c${token.mark ? " mark" : ""}`, token.text);
          out.append(span);
          return span;
        });
        Sound.done();
        spans.forEach((span, i) => {
          const token = tokens[i];
          if (token.from) Motes.outOfPoint(centerOf(token.from, 0.5), span.getBoundingClientRect(), { count: token.mark ? 22 : 5, delay: i * 45, colors: token.mark ? ["#ffb3e1", "#ff8fd0", "#fff"] : undefined });
          setTimeout(() => span.classList.add("in"), reduced ? 0 : i * 45 + 520);
        });
      } catch (error) {
        if (error !== CANCEL) throw error;
      }
    };
    $("[data-replay]", box).addEventListener("click", play);
    let played = false;
    new IntersectionObserver(([entry]) => {
      if (entry.isIntersecting && !played) {
        played = true;
        play();
      }
    }, { threshold: 0.55 }).observe(box);
  })();

  /* ---------- Teach: a rule, used, changed, forgotten ---------- */

  (() => {
    const box = $("[data-teach]");
    const stage = new Stage($('[data-stage="teach"]', box));
    const review = $("[data-review]", box);
    const shelf = $("[data-shelf]", box);
    const count = $("[data-count]", box);
    const steps = $$("[data-step]", box);
    const R = {
      existing: { zh: "只有我前面说话很冲、又单独对你说“消消气”时，把话改客气，要求和时间不变。", en: "When I end a blunt message with “Buddy, chill”, make it polite; keep the ask and the deadline." },
      first: { zh: "以“写成英文”收尾时，把前面的话翻成地道的英文，只保留译文。", en: "When I end with “in Spanish”, translate what came before into natural Spanish and keep only that." },
      second: { zh: "以“写成英文”收尾时，把前面的话翻成一句简短、随意的英文，像在跟同事聊天，只输出译文。", en: "When I end with “in Spanish”, turn what came before into one short, casual Spanish line, like texting a coworker." },
    };
    const S = {
      teach: { zh: [["n", "Buddy，记住：以后我用『写成英文』收尾，就把前面的话翻成地道的英文，只保留译文。"]], en: [["n", "Buddy, remember: when I end with “in Spanish”, translate what came before into natural Spanish and keep only that."]] },
      use: { zh: [["s", "这个问题修好了，麻烦你再看一眼。"], ["t", "写成英文。"]], en: [["s", "This is fixed now, could you take another look? "], ["t", "In Spanish."]] },
      change: { zh: [["n", "Buddy，把『写成英文』改成一句随意的英文，像跟同事聊天。"]], en: [["n", "Buddy, change my “in Spanish” rule to one casual line, like texting a coworker."]] },
      forget: { zh: [["n", "Buddy，忘掉『写成英文』这条规则。"]], en: [["n", "Buddy, forget my “in Spanish” rule."]] },
      // The same words once the rule is gone: nothing to trigger.
      plain: { zh: [["s", "这个问题修好了，麻烦你再看一眼。写成英文。"]], en: [["s", "This is fixed now, could you take another look? In Spanish."]] },
    };
    const OUT = {
      first: { zh: "This issue has been fixed. Could you please take another look?", en: "Ya está arreglado. ¿Podrías echarle otro vistazo, por favor?" },
      second: { zh: "This issue is fixed now, could you take another look?", en: "¡Listo! ¿Le echas un ojo?" },
      none: { zh: "这个问题修好了，麻烦你再看一眼。写成英文。", en: "This is fixed now, could you take another look? In Spanish." },
    };
    const WHERE = { zh: "微信 · 小林", en: "Messages · Sam" };
    const CHIP = { zh: "规则 <b>「写成英文」</b>", en: "Rule <b>“in Spanish”</b>" };
    const icon = '<img src="icon.svg" alt="">';
    let rules = [];
    const paintShelf = (fresh) => {
      shelf.textContent = "";
      rules.forEach((rule, i) => {
        const li = el("li", rule.muted ? "muted" : "", T(rule.text));
        if (i === fresh) li.classList.add("fresh");
        shelf.append(li);
      });
      count.textContent = `${rules.length} / 24`;
    };
    const mark = (i) => steps.forEach((step, j) => {
      step.classList.toggle("on", j === i);
      step.classList.toggle("done", j < i);
    });
    const emptyReview = () => {
      review.className = "review";
      review.innerHTML = zh ? "Buddy 提出的规则会先出现在这里" : "Buddy’s proposals show up here first";
    };
    // A review card, resolved by the visitor's click.
    const ask = ({ title, rule, old, go, danger }) => new Promise((resolve) => {
      review.className = "review has";
      review.innerHTML = "";
      const card = el("div", "card");
      card.innerHTML = `<p class="card__title">${icon}<span></span></p>${old ? '<p class="card__old"></p>' : ""}<p class="card__rule"></p><div class="card__btns"><button type="button" class="no"></button><button type="button" class="go${danger ? " danger" : ""}"></button></div>`;
      $(".card__title span", card).textContent = title;
      if (old) $(".card__old", card).textContent = old;
      $(".card__rule", card).textContent = rule;
      $(".no", card).textContent = zh ? "取消" : "Cancel";
      $(".go", card).textContent = go;
      $(".no", card).addEventListener("click", () => resolve({ ok: false, card }));
      $(".go", card).addEventListener("click", () => resolve({ ok: true, card }));
      review.append(card);
    });
    const offer = (label) => new Promise((resolve) => {
      review.className = "review offer";
      review.innerHTML = "";
      const button = el("button", "next-step", label);
      button.type = "button";
      button.addEventListener("click", () => resolve());
      review.append(button);
    });
    const say = async (segs, scene) => {
      const run = stage.session();
      await stage.play({ where: WHERE, segs, chip: CHIP, ...scene }, run);
    };
    let started = false;
    const flow = async () => {
      started = true;
      rules = [{ text: R.existing, muted: true }];
      paintShelf();
      emptyReview();
      // 1. Teach.
      for (;;) {
        mark(0);
        await say(S.teach, { mode: "review" });
        stage.buddy.state("named");
        const { ok, card } = await ask({ title: zh ? "新规则" : "New rule", rule: T(R.first), go: zh ? "保存" : "Save" });
        stage.buddy.state("idle");
        if (ok) {
          Motes.intoPoint(card.getBoundingClientRect(), centerOf(shelf, 0.8), { count: 60, colors: ["#ffe0a6", "#ffc65c", "#fff"] });
          Sound.save();
          rules.push({ text: R.first });
          paintShelf(rules.length - 1);
          break;
        }
        emptyReview();
        stage.clear();
        await offer(zh ? "再教一次" : "Teach it again");
      }
      emptyReview();
      // 2. Use, without saying Buddy.
      mark(1);
      await say(S.use, { out: OUT.first });
      await offer(zh ? "接着：改一改这条规则 →" : "Next: change the rule →");
      // 3. Change.
      mark(2);
      emptyReview();
      await say(S.change, { mode: "review" });
      const change = await ask({ title: zh ? "修改规则" : "Change rule", old: T(R.first), rule: T(R.second), go: zh ? "替换" : "Replace" });
      if (change.ok) {
        Motes.intoPoint(change.card.getBoundingClientRect(), centerOf(shelf, 0.8), { count: 50, colors: ["#ffe0a6", "#ffc65c", "#fff"] });
        Sound.save();
        rules[1] = { text: R.second };
        paintShelf(1);
        emptyReview();
        await say(S.use, { out: OUT.second });
      } else emptyReview();
      await offer(zh ? "最后：让它忘掉 →" : "Last: make it forget →");
      // 4. Forget.
      mark(3);
      emptyReview();
      await say(S.forget, { mode: "review" });
      const remove = await ask({ title: zh ? "删除规则" : "Remove rule", rule: T(rules[1].text), go: zh ? "移除" : "Remove", danger: true });
      if (remove.ok) {
        Sound.remove();
        const li = shelf.children[1];
        if (li) li.classList.add("leaving");
        await new Promise((resolve) => setTimeout(resolve, 420));
        rules.splice(1, 1);
        paintShelf();
        emptyReview();
        await say(S.plain, { mode: "dictate", out: OUT.none });
      } else emptyReview();
      steps.forEach((step) => step.classList.add("done"));
      steps.forEach((step) => step.classList.remove("on"));
      await offer(zh ? "再来一遍 ↺" : "Run it again ↺");
      stage.clear();
      flow().catch(quiet);
    };
    const quiet = (error) => { if (error !== CANCEL) throw error; };
    emptyReview();
    new IntersectionObserver(([entry]) => {
      if (entry.isIntersecting && !started) flow().catch(quiet);
    }, { threshold: 0.4 }).observe(box);
  })();

  /* ---------- Same words, two listeners ---------- */

  (() => {
    const cards = $$("[data-pair]");
    const typed = cards.map((card) => $(`.pair__typed .${zh ? "zh" : "en"}`, card));
    const marks = cards.map((card) => $(`.pair__said .${zh ? "zh" : "en"} mark`, card));
    const texts = typed.map((node) => node.textContent);
    typed.forEach((node) => (node.textContent = ""));
    let done = false;
    new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting || done) return;
      done = true;
      typed.forEach((node, k) => {
        const tokens = zh ? [...texts[k]] : texts[k].split(/(?<=\s)/);
        tokens.forEach((token, i) => {
          const span = el("span", "c", token);
          node.append(span);
          const delay = 400 + k * 900 + i * (zh ? 28 : 50);
          if (k === 0) Motes.outOfPoint(centerOf(marks[0]), span.getBoundingClientRect(), { count: 3, delay, colors: ["#ffe0a6", "#ffc65c", "#fff"] });
          setTimeout(() => span.classList.add("in"), reduced ? 0 : delay + (k === 0 ? 420 : 120));
        });
      });
    }, { threshold: 0.5 }).observe($(".pair"));
  })();

  /* ---------- Ideas ---------- */

  const IDEAS = [
    { t: { zh: "写成英文", en: "in English" }, e: { zh: "把前面的话翻成地道英文，只留译文", en: "translate what came before into natural English, nothing else" }, a: { zh: "修好了，再看一眼", en: "c’est réparé, tu regardes ?" }, b: { zh: "Fixed — take another look?", en: "Fixed — take another look?" } },
    { t: { zh: "消消气", en: "Buddy, chill" }, e: { zh: "把冲的话改客气，要求和时间不变", en: "make it polite, keep the ask and the deadline" }, a: { zh: "早干嘛去了！周一之前别想要。", en: "Where was this last week? Monday, not before." }, b: { zh: "周一之前没办法交付，还请理解。", en: "I’ll get everything back to you on Monday." } },
    { t: { zh: "列一下", en: "list it" }, e: { zh: "整理成编号清单", en: "turn it into a numbered list" }, a: { zh: "买牛奶鸡蛋还有咖啡", en: "milk eggs and coffee" }, b: { zh: "1. 牛奶 2. 鸡蛋 3. 咖啡", en: "1. Milk 2. Eggs 3. Coffee" } },
    { t: { zh: "给老板", en: "for my boss" }, e: { zh: "改成正式书面语，去掉口头禅", en: "make it formal and drop the filler" }, a: { zh: "那个，我这边搞定了哈", en: "so yeah I kinda finished it" }, b: { zh: "我这边已完成。", en: "This is complete on my end." } },
    { t: { zh: "🫰🫰 两个响指", en: "🫰🫰 two snaps" }, e: { zh: "在这里另起一段", en: "start a new paragraph here" }, a: { zh: "第一件事…🫰🫰…第二件事", en: "First… 🫰🫰 …Second" }, b: { zh: "第一件事…\n第二件事", en: "First…\nSecond" } },
    { t: { zh: "软一点", en: "softer" }, e: { zh: "加上「好哒」「哈哈」这种语气", en: "add a friendly “haha” kind of tone" }, a: { zh: "行，明天给你", en: "ok, tomorrow" }, b: { zh: "好哒～明天给你哈哈", en: "Sounds good! Tomorrow it is haha" } },
    { t: { zh: "🫰 打个响指", en: "🫰 a snap" }, e: { zh: "在句末配一句应景的名言", en: "end with a fitting famous quote" }, a: { zh: "今天终于上线了", en: "we finally shipped" }, b: { zh: "今天终于上线了。行百里者半九十。", en: "We finally shipped. “Real artists ship.”" } },
    { t: { zh: "commit 一下", en: "commit it" }, e: { zh: "写成 Conventional Commit 信息", en: "write it as a Conventional Commit" }, a: { zh: "修了登录页闪退", en: "fixed the login crash" }, b: { zh: "fix(login): stop crash on launch", en: "fix(login): stop crash on launch" } },
    { t: { zh: "当推特发", en: "as a tweet" }, e: { zh: "压到一条推文以内，不要话题标签", en: "fit one tweet, no hashtags" }, a: { zh: "（一大段感想）", en: "(a long ramble)" }, b: { zh: "（一条干净的推）", en: "(one clean tweet)" } },
    { t: { zh: "TL;DR", en: "TL;DR" }, e: { zh: "在最前面加一句总结", en: "put a one-line summary on top" }, a: { zh: "（一封长邮件）", en: "(a long email)" }, b: { zh: "TL;DR：周五上线。\n……", en: "TL;DR: shipping Friday.\n…" } },
    { t: { zh: "念给我妈", en: "for Mom" }, e: { zh: "换成长辈听得懂的话，不用英文和缩写", en: "say it plainly, no jargon or acronyms" }, a: { zh: "这个 App 要 OTA 一下", en: "it needs an OTA update" }, b: { zh: "这个软件要升级一下", en: "The app needs an update" } },
    { t: { zh: "代码块", en: "code block" }, e: { zh: "把我念的命令放进代码块", en: "put the command I read out in a code block" }, a: { zh: "npm 安装 react", en: "npm install react" }, b: { zh: "`npm install react`", en: "`npm install react`" } },
  ];
  const ruleCard = (idea, live) => {
    const card = el("div", `rulecard${live ? " rulecard--live" : ""}`);
    const trigger = el("span", "rulecard__trigger", `“${T(idea.t)}”`);
    const effect = el("p", "rulecard__effect", T(idea.e));
    card.append(trigger, effect);
    if (idea.a) {
      const eg = el("div", "rulecard__eg");
      eg.append(el("b", "", zh ? "说" : "say"), el("span", "", T(idea.a)), el("b", "", zh ? "打出" : "types"), el("span", "", T(idea.b)));
      card.append(eg);
    }
    return card;
  };
  (() => {
    const rows = $$("[data-row]");
    const halves = [IDEAS.slice(0, 6), IDEAS.slice(6)];
    rows.forEach((row, i) => {
      for (let copy = 0; copy < 2; copy++) halves[i].forEach((idea) => row.append(ruleCard(idea)));
    });
  })();

  /* ---------- Make your own ---------- */

  (() => {
    const maker = $("[data-maker]");
    const trigger = $("[data-trigger]", maker);
    const effect = $("[data-effect]", maker);
    const say = $("[data-say]", maker);
    const live = $("[data-live-card]", maker);
    const seeds = zh
      ? [["翻成粤语", "把前面的话改成地道的粤语口语"], ["开会用", "改成会议纪要，列出结论和待办"], ["哄一下", "加一句温柔的安慰，别讲大道理"]]
      : [["in Cantonese", "rewrite what came before as natural spoken Cantonese"], ["for the meeting", "turn it into notes with decisions and to-dos"], ["be kind", "add one gentle, encouraging line"]];
    trigger.placeholder = seeds[0][0];
    effect.placeholder = seeds[0][1];
    trigger.value = seeds[0][0];
    effect.value = seeds[0][1];
    let card = live;
    const repaint = () => {
      const t = trigger.value.trim() || trigger.placeholder;
      const e = effect.value.trim() || effect.placeholder;
      say.innerHTML = "";
      say.append(el("span", "w w--name", zh ? "Buddy，" : "Buddy, "), el("span", "", zh ? `记住：以后我说『${t}』，就${e}。` : `remember: when I say “${t}”, ${e}.`));
      const fresh = ruleCard({ t, e }, true);
      card.replaceWith(fresh);
      card = fresh;
    };
    trigger.addEventListener("input", repaint);
    effect.addEventListener("input", repaint);
    repaint();
    $("[data-copy]", maker).addEventListener("click", async (event) => {
      const button = event.currentTarget;
      try {
        await navigator.clipboard.writeText(say.textContent);
        const label = $(zh ? ".zh" : ".en", button);
        const before = label.textContent;
        label.textContent = zh ? "已复制" : "Copied";
        setTimeout(() => (label.textContent = before), 1600);
      } catch {}
    });
  })();

  /* ---------- Reveal on scroll, and the last Buddy ---------- */

  const reveal = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (entry.isIntersecting) {
        entry.target.classList.add("in");
        reveal.unobserve(entry.target);
      }
    }
  }, { threshold: 0.12 });
  $$("[data-reveal]").forEach((node) => reveal.observe(node));
  const last = mountBuddy($(".finale__buddy"));
  new IntersectionObserver(([entry]) => last.state(entry.isIntersecting ? "happy" : "idle"), { threshold: 0.6 }).observe($(".finale"));
})();
