import { isEchoId } from "./echo-identity.ts";
import { inputTrace } from "./input-trace";
import type { Definitions, Echo, LoadoutCard, PlayerLoadout } from "./loadout";
import { validateLoadout } from "./loadout";
import { drawCardFace } from "./hud";
import { legalCardLevels } from "./deck-levels";
import { sortCatalog, type DeckSort } from "./deck-sort";
import { detailLevelValues } from "./card-detail-values.js";
import type { LayoutConfig } from "./layout";
import type { Card } from "./model";
import { details, bookStats } from "virtual:cg-card-definitions";

type Slots = {
  cards: (LoadoutCard | null)[];
  companions: (LoadoutCard | null)[];
  echo: Echo;
};
type Category = "cards" | "companions";
const empty = (): Slots => ({
  cards: Array(8).fill(null),
  companions: Array(3).fill(null),
  echo: null,
});
const filtered = new Set([
  "test_instant",
  "test_stop",
  "test_keep",
  "empty_mind",
]);
const storage = "cg-decks-v1",
  legacy = "cg-loadout-v1";
export function mountLoadoutEditor(
  host: HTMLElement,
  defs: Definitions,
  hash: string,
) {
  let decks: Slots[] = [empty()],
    selected = 0,
    mode: "overview" | Category = "overview",
    page = 0,
    type = "all",
    quality = "all",
    cost = "all",
    sort: DeckSort = "cost_asc";
  const candidateLevels: Record<string, number> = {};
  let drag: {
    id: number;
    x: number;
    y: number;
    offsetX: number;
    offsetY: number;
    moved: boolean;
    preview: HTMLElement | null;
  } | null = null;
  let renderPending = false;
  function cancelDrag() {
    if (!drag) return;
    inputTrace("deck.cancel", {pointer: drag.id, moved: drag.moved});
    drag.preview?.remove();
    drag = null;
    if (renderPending) {
      renderPending = false;
      render();
    }
  }
  const interruptDrag = () => cancelDrag();
  const visibilityDrag = () => {
    if (document.visibilityState !== "visible") cancelDrag();
  };
  window.addEventListener("blur", interruptDrag);
  window.addEventListener("pagehide", interruptDrag);
  document.addEventListener("visibilitychange", visibilityDrag);

  let storageReadable = true,
    saveError = "";
  let layout: LayoutConfig | null = null;
  void fetch("/layout.json")
    .then((r) => r.json())
    .then((x) => {
      layout = x;
      render();
      updateSummary();
    });
  try {
    const saved = JSON.parse(localStorage.getItem(storage) ?? "null");
    const validCard = (c: unknown) =>
      c === null ||
      (typeof c === "object" &&
        c !== null &&
        typeof (c as LoadoutCard).kind === "string" &&
        Number.isSafeInteger((c as LoadoutCard).level));
    const decode = (d: Slots) => {
      if (
        !d ||
        !Array.isArray(d.cards) ||
        !Array.isArray(d.companions) ||
        d.cards.length > 8 ||
        d.companions.length > 3 ||
        !d.cards.every(validCard) ||
        !d.companions.every(validCard)
      )
        throw Error("invalid stored deck");
      if (
        d.echo !== undefined && d.echo !== null && !isEchoId(d.echo)
      )
        throw Error("invalid echo");
      return {
        cards: Array.from({ length: 8 }, (_, i) => d.cards[i] ?? null),
        companions: Array.from(
          { length: 3 },
          (_, i) => d.companions[i] ?? null,
        ),
        echo: d.echo ?? null,
      };
    };
    if (saved !== null) {
      if (
        !Array.isArray(saved.decks) ||
        !saved.decks.length ||
        !Number.isInteger(saved.selected) ||
        saved.selected < 0 ||
        saved.selected >= saved.decks.length
      )
        throw Error("invalid stored decks");
      decks = saved.decks.map(decode);
      selected = saved.selected;
      if (
        saved.candidateLevels &&
        typeof saved.candidateLevels === "object" &&
        !Array.isArray(saved.candidateLevels)
      )
        for (const [kind, level] of Object.entries(saved.candidateLevels)) {
          if (
            typeof level === "number" &&
            legalCardLevels(defs[kind] ?? {}).includes(level)
          )
            candidateLevels[kind] = level;
        }
    } else {
      const old = JSON.parse(localStorage.getItem(legacy) ?? "null");
      if (old?.loadout) decks = [decode(old.loadout)];
    }
  } catch {
    decks = [empty()];
    selected = 0;
    storageReadable = false;
    saveError = "原卡组数据无法读取，未覆盖原数据";
  }
  const panel = document.createElement("section");
  panel.className = "deck-overlay";
  panel.hidden = true;
  const stage = document.createElement("div");
  stage.className = "deck-stage";
  panel.append(stage);
  document.body.append(panel);
  const overview = document.createElement("section");
  overview.className = "launcher-deck";
  host.append(overview);
  const top = document.createElement("div");
  top.className = "launcher-deck-top";
  const menu = document.createElement("details");
  menu.className = "launcher-deck-menu";
  const dots = document.createElement("summary");
  dots.textContent = "…";
  dots.setAttribute("aria-label", "卡组操作");
  menu.append(dots);
  const title = document.createElement("h2");
  const echoButton = document.createElement("button");
  echoButton.type = "button";
  echoButton.className = "echo-entry";
  echoButton.textContent = "回响";
  echoButton.setAttribute("aria-label", "回响");
  title.append(echoButton);
  const select = document.createElement("select");
  select.setAttribute("aria-label", "选择卡组");
  top.append(menu, title, select);
  overview.append(top);
  const clear = document.createElement("button");
  clear.textContent = "清空卡组";
  clear.type = "button";
  const add = document.createElement("button");
  add.textContent = "新建卡组";
  add.type = "button";
  const menuItems = document.createElement("div");
  menuItems.className = "launcher-deck-menu-items";
  menuItems.append(clear, add);
  menu.append(menuItems);
  const closeMenu = (event: Event) => {
    if (!menu.contains(event.target as Node)) menu.open = false;
  };
  const menuEscape = (event: KeyboardEvent) => {
    if (event.key === "Escape" && menu.open) {
      menu.open = false;
      dots.focus();
    }
  };
  document.addEventListener("pointerdown", closeMenu);
  document.addEventListener("keydown", menuEscape);
  const echoSelect = document.createElement("select");
  echoSelect.setAttribute("aria-label", "选择回响");
  for (const [value, text] of [
    ["", "无回响"],
    ["expensive_spell_caster", "放大法术的回响"],
    ["cheap_spell_caster", "放小法术的回响"],
    ["six_companion_carrier", "六个伙伴的回响"],
    ["resource_converter", "到处乱走的回响"],
    ["teleporter", "乱跳难抓的回响"],
    ["normal_attack_striker", "平A打人的回响"],
    ["healer", "挨打奶人的回响"],
    ["five_cost_animal_strengthener", "五费一个的回响"],
    ["big_animal_strengthener", "养大动物的回响"],
    ["three_colored", "红色·三种颜色的回响"],
    ["bond_strengthener", "拉线强化的回响"],
    ["dark_caster_commander", "叠条喊人的回响"],
    ["card_order_strengthener", "三种调子的回响"],
  ]) {
    const option = document.createElement("option");
    option.value = value;
    option.textContent = text;
    echoSelect.append(option);
  }
  const echoDialog = document.createElement("dialog");
  echoDialog.className = "echo-dialog";
  const echoHeading = document.createElement("h3");
  echoHeading.textContent = "选择回响";
  const echoClose = document.createElement("button");
  echoClose.type = "button";
  echoClose.textContent = "关闭";
  echoClose.onclick = () => echoDialog.close();
  echoDialog.append(echoHeading, echoSelect, echoClose);
  overview.append(echoDialog);
  echoButton.onclick = () => {
    if (!locked) echoDialog.showModal();
  };
  echoSelect.onchange = () => {
    if (locked) return;
    const old = current().echo;
    current().echo = (echoSelect.value || null) as Echo;
    if (!save()) {
      current().echo = old;
      echoSelect.value = old ?? "";
    } else echoDialog.close();
  };
  const equipped = document.createElement("div");
  equipped.className = "equipped-summary";
  equipped.setAttribute("aria-label", "当前装备卡组");
  overview.append(equipped);
  const controls: HTMLButtonElement[] = [];
  const openCategory = (category: Category, slot?: number) => {
    if (locked) return;
    panel.hidden = false;
    mode = category;
    page = 0;
    sort = "cost_asc";
    render();
    resize();
    if (slot !== undefined)
      stage
        .querySelector<HTMLElement>(
          `[data-zone=equipped][data-index="${slot}"]`,
        )
        ?.focus();
  };
  clear.onclick = () => {
    menu.open = false;
    if (!window.confirm("确定清空当前卡组？")) return;
    const old = decks[selected];
    decks[selected] = empty();
    if (!save()) {
      decks[selected] = old;
      updateSummary();
      return;
    }
    openCategory("cards");
  };
  add.onclick = () => {
    menu.open = false;
    const previous = selected;
    decks.push(empty());
    selected = decks.length - 1;
    if (!save()) {
      decks.pop();
      selected = previous;
      updateSummary();
      return;
    }
    openCategory("cards");
  };
  select.onchange = () => {
    const previous = selected;
    selected = Number(select.value);
    if (!save()) {
      selected = previous;
      updateSummary();
      return;
    }
    if (errors().length) openCategory("cards");
  };
  function resize() {
    const scale = Math.min(panel.clientWidth / 1536, panel.clientHeight / 706);
    stage.style.transform = `translate(-50%,-50%) scale(${scale})`;
  }
  const observer = new ResizeObserver(resize);
  observer.observe(panel);
  function save() {
    try {
      if (!storageReadable) throw Error("原卡组数据无法读取");
      localStorage.setItem(
        storage,
        JSON.stringify({ configHash: hash, selected, decks, candidateLevels }),
      );
      saveError = "";
      updateSummary();
      return true;
    } catch {
      saveError = "保存失败，请检查本地存储";
      return false;
    }
  }
  function current() {
    return decks[selected];
  }
  function loadout(): PlayerLoadout {
    return {
      cards: current().cards.filter((x): x is LoadoutCard => !!x),
      companions: current().companions.filter((x): x is LoadoutCard => !!x),
      echo: current().echo,
    };
  }
  function errors() {
    const l = loadout();
    const out = validateLoadout(l, defs);
    if (l.companions.length !== 3)
      out.push(`伙伴卡还需 ${3 - l.companions.length} 张`);
    for (const card of [...l.cards, ...l.companions])
      if (!levels(card.kind).includes(card.level))
        out.push(`等级不受支持：${card.kind} ${card.level}`);
    return out;
  }
  function node(
    tag: string,
    cls: string,
    x: number,
    y: number,
    w: number,
    h: number,
    text?: string,
  ) {
    const e = document.createElement(tag);
    e.className = cls;
    Object.assign(e.style, {
      position: "absolute",
      left: `${x}px`,
      top: `${y}px`,
      width: `${w}px`,
      height: `${h}px`,
    });
    if (text !== undefined) e.textContent = text;
    stage.append(e);
    return e;
  }
  function button(
    text: string,
    x: number,
    y: number,
    w: number,
    h: number,
    fn: () => void,
  ) {
    const e = node(
      "button",
      "deck-button",
      x,
      y,
      w,
      h,
      text,
    ) as HTMLButtonElement;
    e.type = "button";
    e.onclick = fn;
    return e;
  }
  function label(text: string, x: number, y: number, w: number, h: number) {
    return node("div", "deck-label", x, y, w, h, text);
  }
  function levels(kind: string) {
    return legalCardLevels(defs[kind] ?? {});
  }
  function makeCard(kind: string, level: number): Card {
    const d = defs[kind] ?? {};
    return {
      id: 0,
      kind,
      level,
      cost: Number(d.base_cost ?? 0),
      display_name: String(d.display_name ?? kind),
      category: String(d.category ?? "spell"),
      target_mode: String(d.target_mode ?? "point"),
      preview_type: "point",
      preview_radius: null,
      preview_width: null,
      available: true,
    };
  }
  function paint(
    container: HTMLElement,
    card: LoadoutCard | null,
    w: number,
    h: number,
  ) {
    const canvas = document.createElement("canvas");
    canvas.width = w * 2;
    canvas.height = h * 2;
    canvas.style.width = "100%";
    canvas.style.height = "100%";
    container.append(canvas);
    const ctx = canvas.getContext("2d");
    if (!ctx || !layout) return;
    ctx.scale(2, 2);
    drawCardFace(
      ctx,
      { x: 1, y: 1, width: w - 2, height: h - 2 },
      card ? makeCard(card.kind, card.level) : null,
      1,
      layout,
    );
  }
  function updateSummary() {
    echoSelect.value = current().echo ?? "";
    echoButton.textContent =
      current().echo === "expensive_spell_caster"
        ? "回响 · 放大法术的"
        : current().echo === "cheap_spell_caster"
          ? "回响 · 放小法术的"
          : current().echo === "six_companion_carrier"
            ? "回响 · 六个伙伴的"
            : current().echo === "teleporter"
              ? "回响 · 乱跳难抓的"
              : current().echo === "resource_converter"
                ? "回响 · 到处乱走的"
                : current().echo === "normal_attack_striker"
                  ? "回响 · 平A打人的"
                  : current().echo === "healer"
                    ? "回响 · 挨打奶人的"
                    : current().echo === "five_cost_animal_strengthener"
                      ? "回响 · 五费一个的"
                      : current().echo === "big_animal_strengthener"
                        ? "回响 · 养大动物的"
                        : current().echo === "card_order_strengthener"
                          ? "回响 · 三种调子的"
                          : current().echo === "dark_caster_commander"
                            ? "回响 · 叠条喊人的"
                            : current().echo === "bond_strengthener"
                              ? "回响 · 拉线强化的"
                              : current().echo === "three_colored"
                                ? "回响 · 红色·三种颜色的"
                                : "回响 · 无";
    select.replaceChildren();
    decks.forEach((_, i) => {
      const option = document.createElement("option");
      option.value = String(i);
      option.textContent = `卡组 ${i + 1}`;
      select.append(option);
    });
    select.value = String(selected);
    equipped.replaceChildren();
    controls.length = 0;
    for (const category of ["cards", "companions"] as const) {
      const row = document.createElement("section");
      row.className = "launcher-card-row";
      const heading = document.createElement("h3");
      heading.textContent =
        category === "cards"
          ? `基础卡 ${current().cards.filter(Boolean).length}/8`
          : `伙伴卡 ${current().companions.filter(Boolean).length}/3`;
      row.append(heading);
      const items = document.createElement("div");
      items.className = "launcher-card-slots";
      for (const [slot, card] of current()[category].entries()) {
        const item = document.createElement("button");
        item.type = "button";
        item.className = "equipped-summary-card";
        item.disabled = locked;
        controls.push(item);
        item.setAttribute(
          "aria-label",
          `${category === "cards" ? "基础卡" : "伙伴卡"}槽位 ${slot + 1}`,
        );
        item.onclick = () => {
          if (!locked) openCategory(category, slot);
        };
        item.title = card
          ? `${String(defs[card.kind]?.display_name ?? card.kind)} Lv${card.level}`
          : "空卡槽";
        paint(item, card, 105, 118);
        const level = document.createElement("span");
        level.textContent = card ? `Lv${card.level}` : "空";
        item.append(level);
        items.append(item);
      }
      row.append(items);
      const edit = document.createElement("button");
      edit.type = "button";
      edit.textContent = category === "cards" ? "基础卡 →" : "伙伴卡 →";
      edit.onclick = () => openCategory(category);
      edit.disabled = locked;
      controls.push(edit);
      row.append(edit);
      equipped.append(row);
    }
    const stats = document.createElement("p");
    stats.className = "launcher-book";
    stats.textContent = `魔法书　　生命 ${bookStats.health}　　攻击 ${bookStats.attack}`;
    equipped.append(stats);
  }
  let locked = false;
  function available(category: Category) {
    const equipped = new Set(
      current()
        [category].filter(Boolean)
        .map((c) => c!.kind),
    );
    const entries = Object.entries(defs)
      .filter(
        ([k, d]) =>
          !filtered.has(k) &&
          !equipped.has(k) &&
          (category === "companions"
            ? d.category === "companion"
            : ["spell", "summon"].includes(String(d.category))),
      )
      .filter(
        ([, d]) =>
          (type === "all" || d.category === type) &&
          (quality === "all" || String(d.quality ?? "unknown") === quality) &&
          (category === "companions" ||
            cost === "all" ||
            String(d.base_cost) === cost),
      );
    return sortCatalog(
      entries,
      sort,
      (kind) =>
        candidateLevels[kind] ??
        (levels(kind).includes(18) ? 18 : (levels(kind).at(-1) ?? 1)),
    );
  }
  function cardElement(
    c: LoadoutCard | null,
    x: number,
    y: number,
    w: number,
    category: Category,
    index: number,
    zone: "equipped" | "catalog",
  ) {
    const h = Math.round(w * 1.12);
    const el = node("div", "deck-card", x, y, w, h);
    el.dataset.zone = zone;
    el.dataset.index = String(index);
    el.dataset.kind = c?.kind ?? "";
    el.tabIndex = 0;
    if (c) paint(el, c, w, h);
    else el.classList.add("deck-empty");
    if (mode === "overview") {
      el.onclick = () => {
        mode = category;
        page = 0;
        render();
      };
      return;
    }
    if (!c) return;
    el.onpointerdown = (e) => {
      if (drag || locked) { inputTrace("deck.rejected", {pointer: e.pointerId, locked, owner: drag?.id ?? null}); return; }
      inputTrace("deck.begin", {pointer: e.pointerId, zone, index});
      const rect = el.getBoundingClientRect();
      drag = {
        id: e.pointerId,
        x: e.clientX,
        y: e.clientY,
        offsetX: e.clientX - rect.left,
        offsetY: e.clientY - rect.top,
        moved: false,
        preview: null,
      };
      try {
        el.setPointerCapture(e.pointerId);
      } catch {
        cancelDrag();
        return;
      }
      e.preventDefault();
    };
    el.onpointermove = (e) => {
      if (!drag || drag.id !== e.pointerId) return;
      if (
        !drag.moved &&
        Math.hypot(e.clientX - drag.x, e.clientY - drag.y) > 6
      ) {
        drag.moved = true;
        const rect = el.getBoundingClientRect();
        const preview = document.createElement("div");
        preview.className = "deck-drag-preview";
        preview.style.width = `${rect.width}px`;
        preview.style.height = `${rect.height}px`;
        const source = el.querySelector("canvas");
        if (source) {
          const copy = document.createElement("canvas");
          copy.width = source.width;
          copy.height = source.height;
          copy.style.width = "100%";
          copy.style.height = "100%";
          copy.getContext("2d")?.drawImage(source, 0, 0);
          preview.append(copy);
        }
        document.body.append(preview);
        drag.preview = preview;
      }
      if (drag.preview) {
        drag.preview.style.left = `${e.clientX - drag.offsetX}px`;
        drag.preview.style.top = `${e.clientY - drag.offsetY}px`;
      }
    };
    el.onpointerup = (e) => {
      if (!drag || drag.id !== e.pointerId) return;
      const moved = drag.moved || Math.hypot(e.clientX - drag.x, e.clientY - drag.y) > 6;
      inputTrace("deck.end", {pointer: e.pointerId, zone, index, moved});
      drag.preview?.remove();
      drag = null;
      if (!moved) {
        detail(c, category, zone, index);
        return;
      }
      const target = document
        .elementFromPoint(e.clientX, e.clientY)
        ?.closest<HTMLElement>("[data-zone]");
      const slots = current()[category];
      let changed = false;
      if (target?.dataset.zone === "equipped") {
        const dest = Number(target.dataset.index);
        if (Number.isInteger(dest) && dest >= 0 && dest < slots.length) {
          if (zone === "catalog") {
            const replaced = slots[dest];
            if (replaced) candidateLevels[replaced.kind] = replaced.level;
            const old = slots.findIndex((v) => v?.kind === c.kind);
            if (old >= 0) slots[old] = null;
            slots[dest] = c;
          } else {
            [slots[index], slots[dest]] = [slots[dest], slots[index]];
          }
          changed = true;
        }
      } else if (
        zone === "equipped" &&
        (() => {
          const album = stage.querySelector(".deck-album");
          if (!album) return false;
          const r = album.getBoundingClientRect();
          return (
            e.clientX >= r.left &&
            e.clientX <= r.right &&
            e.clientY >= r.top &&
            e.clientY <= r.bottom
          );
        })()
      ) {
        candidateLevels[c.kind] = c.level;
        slots.splice(index, 1);
        const rest = slots.filter((v): v is LoadoutCard => v !== null);
        slots.splice(
          0,
          slots.length,
          ...rest,
          ...Array(slots.length + 1 - rest.length).fill(null),
        );
        changed = true;
      }
      if (changed) save();
      renderPending = false;
      render();
    };
    el.onpointercancel = (e) => {
      if (drag?.id === e.pointerId) cancelDrag();
    };
    el.onlostpointercapture = (e) => {
      if (drag?.id === e.pointerId) cancelDrag();
    };
  }
  function detail(
    card: LoadoutCard,
    category: Category,
    zone: "equipped" | "catalog",
    index: number,
  ) {
    const shade = node("div", "deck-shade", 0, 0, 1536, 706);
    const box = document.createElement("div");
    box.className = "deck-detail";
    shade.append(box);
    const close = document.createElement("button");
    close.textContent = "×";
    close.className = "deck-detail-close";
    close.onclick = () => {
      shade.remove();
      render();
    };
    box.append(close);
    const title = document.createElement("h2");
    title.textContent = "卡牌详情";
    box.append(title);
    const face = document.createElement("div");
    face.className = "deck-detail-face";
    box.append(face);
    paint(face, card, 220, 246);
    const info = document.createElement("div");
    info.className = "deck-detail-info";
    box.append(info);
    const def = defs[card.kind] ?? {},
      extra = details[card.kind];
    const name = document.createElement("h2");
    name.textContent = String(def.display_name ?? card.kind);
    info.append(name);
    const meta = document.createElement("p");
    meta.textContent = `${def.category === "companion" ? "伙伴卡" : def.category === "summon" ? "召唤卡" : "咒语卡"} · ${({ common: "普通（白）", rare: "稀有（蓝）", epic: "史诗（紫）", legendary: "传说（金）", forbidden: "禁忌", radiant: "光辉", abyss: "深渊" } as Record<string, string>)[String(def.quality)] ?? "稀有度未配置"}${def.category === "companion" ? "" : ` · ${String(def.base_cost ?? 0)}费`}`;
    info.append(meta);
    if (extra?.description) {
      const desc = document.createElement("p");
      desc.textContent = extra.description;
      info.append(desc);
    }
    const stats = document.createElement("p");
    const updateStats = () => {
      const values = detailLevelValues(
        card.kind,
        extra?.parameters ?? {},
        card.level,
        extra?.levels?.[String(card.level)],
      );
      stats.textContent =
        values && typeof values === "object"
          ? Object.entries(values as Record<string, unknown>)
              .map(
                ([k, v]) =>
                  `${({ max_hp: "生命", health: "生命", damage: "伤害", heal: "治疗", uses: "使用次数", shield: "护盾", damage12: "第一、二段伤害", damage3: "第三段伤害", first: "首次", later: "后续" } as Record<string, string>)[k] ?? (/^damage[0-5]$/.test(k) ? `伤害 ${k.slice(-1)}` : k)}: ${String(v)}`,
              )
              .join(" · ")
          : "";
    };
    updateStats();
    info.append(stats);
    const lv = document.createElement("select");
    lv.setAttribute("aria-label", "卡牌等级");
    for (const n of levels(card.kind)) {
      const option = document.createElement("option");
      option.value = String(n);
      option.textContent = `Lv${n}`;
      lv.append(option);
    }
    lv.value = String(card.level);
    lv.onchange = () => {
      card.level = Number(lv.value);
      if (zone === "equipped") current()[category][index] = card;
      else candidateLevels[card.kind] = card.level;
      updateStats();
      if (!save()) warning.textContent = saveError;
      else warning.textContent = "";
    };
    const warning = document.createElement("p");
    warning.className = "deck-error-inline";
    warning.setAttribute("role", "alert");
    info.append(warning);
    const levelRow = document.createElement("div");
    levelRow.className = "deck-level-row";
    const levelLabel = document.createElement("span");
    levelLabel.textContent = "卡牌等级";
    levelRow.append(levelLabel, lv);
    info.append(levelRow);
  }
  function control(
    name: string,
    values: [string, string][],
    x: number,
    y: number,
    change: (v: string) => void,
  ) {
    const d = node(
      "details",
      "deck-control",
      x,
      y,
      215,
      48,
    ) as HTMLDetailsElement;
    const summary = document.createElement("summary");
    summary.textContent = name;
    d.append(summary);
    const list = document.createElement("div");
    list.className = "deck-options";
    d.append(list);
    for (const [value, text] of values) {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = text;
      b.onclick = () => {
        change(value);
        page = 0;
        render();
      };
      list.append(b);
    }
  }
  function render() {
    inputTrace("deck.render", {locked, dragging: drag !== null, mode});
    if (panel.hidden) return;
    if (drag) {
      renderPending = true;
      return;
    }
    stage.replaceChildren();
    if (saveError) {
      const error = label(saveError, 310, 680, 800, 26);
      error.className = "deck-error";
    }
    node("div", "deck-header", 0, 0, 1536, 58);
    button("←", 20, 8, 52, 42, () => {
      if (mode !== "overview") {
        mode = "overview";
        render();
        return;
      }
      const e = errors();
      if (e.length) {
        const alert = label(e.join("；"), 310, 684, 1000, 22);
        alert.className = "deck-error";
        return;
      }
      if (!save()) {
        render();
        return;
      }
      panel.hidden = true;
    });
    label(
      mode === "overview"
        ? "总览 / 魔法书"
        : mode === "cards"
          ? "基础卡编辑"
          : "伙伴卡编辑",
      80,
      14,
      350,
      36,
    );
    if (mode === "overview") {
      label("我的卡组", 35, 90, 200, 35);
      const deckList = node("div", "deck-list", 25, 140, 205, 478);
      decks.forEach((_, i) => {
        const item = document.createElement("button");
        item.type = "button";
        item.className = "deck-button";
        item.textContent = `卡组 ${i + 1}${i === selected ? " · 已选择" : ""}`;
        item.onclick = () => {
          selected = i;
          save();
          render();
        };
        deckList.append(item);
      });
      const add = document.createElement("button");
      add.type = "button";
      add.className = "deck-button deck-add";
      add.textContent = "+";
      add.onclick = () => {
        decks.push(empty());
        selected = decks.length - 1;
        save();
        render();
      };
      deckList.append(add);
      label("回响", 784, 88, 160, 35);
      label(
        `基础卡 ${current().cards.filter(Boolean).length}/8`,
        310,
        170,
        200,
        28,
      );
      label(
        `伙伴卡 ${current().companions.filter(Boolean).length}/3`,
        310,
        400,
        200,
        28,
      );
      for (let i = 0; i < 8; i++)
        cardElement(
          current().cards[i],
          310 + i * 122,
          202,
          105,
          "cards",
          i,
          "equipped",
        );
      for (let i = 0; i < 3; i++)
        cardElement(
          current().companions[i],
          591 + i * 185,
          430,
          126,
          "companions",
          i,
          "equipped",
        );
      button("基础卡 →", 1320, 270, 180, 48, () => {
        mode = "cards";
        page = 0;
        sort = "cost_asc";
        render();
      });
      button("伙伴卡 →", 1320, 430, 180, 48, () => {
        mode = "companions";
        page = 0;
        sort = "cost_asc";
        render();
      });
      const book = label(
        `魔法书 130             生命 ${bookStats.health}             攻击 ${bookStats.attack}`,
        540,
        632,
        620,
        50,
      );
      book.classList.add("deck-book");
      return;
    }
    const category = mode;
    label("回响", 57, 88, 160, 35);
    label("我的卡组", 45, 256, 200, 35);
    node(
      "div",
      "deck-button deck-current",
      32,
      288,
      206,
      80,
      `卡组 ${selected + 1}`,
    );
    button(
      category === "cards" ? "基础卡" : "伙伴卡",
      1294,
      91,
      216,
      73,
      () => {
        mode = category === "cards" ? "companions" : "cards";
        page = 0;
        type = "all";
        quality = "all";
        cost = "all";
        sort = "cost_asc";
        render();
      },
    );
    const start = category === "cards" ? 336 : 481,
      step = category === "cards" ? 115 : 214,
      width = category === "cards" ? 100 : 120;
    current()[category].forEach((c, i) =>
      cardElement(
        c,
        start + i * step,
        category === "cards" ? 87 : 109,
        width,
        category,
        i,
        "equipped",
      ),
    );
    const top = category === "cards" ? 238 : 290;
    node("div", "deck-album", 305, top, 965, 639 - top);
    const pool = available(category),
      pages = Math.max(1, Math.ceil(pool.length / 8));
    page = Math.min(page, pages - 1);
    for (let i = 0; i < 8; i++) {
      const item = pool[page * 8 + i],
        x =
          (category === "cards" ? 357 : 359) +
          (category === "cards" ? 218 : 220) * (i % 4),
        y =
          (category === "cards" ? 276 : 330) +
          (category === "cards" ? 178 : 151) * Math.floor(i / 4);
      cardElement(
        item
          ? {
              kind: item[0],
              level:
                candidateLevels[item[0]] ??
                (levels(item[0]).includes(18)
                  ? 18
                  : (levels(item[0]).at(-1) ?? 1)),
            }
          : null,
        x,
        y,
        category === "cards" ? 122 : 103,
        category,
        i,
        "catalog",
      );
    }
    button("◀", 380, 645, 50, 45, () => {
      page = Math.max(0, page - 1);
      render();
    });
    label(`${page + 1} / ${pages}`, 750, 645, 120, 40);
    button("▶", 1170, 645, 50, 45, () => {
      page = Math.min(pages - 1, page + 1);
      render();
    });
    if (category === "cards")
      control(
        "类型",
        [
          ["all", "全部"],
          ["summon", "召唤卡"],
          ["spell", "咒语卡"],
        ],
        1295,
        320,
        (v) => (type = v),
      );
    control(
      "筛选",
      [
        ["all", "全部"],
        ...Array.from(
          new Set(
            Object.values(defs).map((d) => String(d.quality ?? "unknown")),
          ),
        ).map(
          (x) =>
            [
              x,
              (
                {
                  common: "普通（白）",
                  rare: "稀有（蓝）",
                  epic: "史诗（紫）",
                  legendary: "传说（金）",
                  forbidden: "禁忌",
                  radiant: "光辉",
                  abyss: "深渊",
                  unknown: "未配置",
                } as Record<string, string>
              )[x] ?? x,
            ] as [string, string],
        ),
      ],
      1295,
      category === "cards" ? 440 : 493,
      (v) => (quality = v),
    );
    if (category === "cards")
      control(
        "魔力费",
        [
          ["all", "全部"],
          ...Array.from(
            new Set(
              Object.values(defs)
                .filter(
                  (d) => d.category === "spell" || d.category === "summon",
                )
                .map((d) => String(d.base_cost)),
            ),
          ).map((x) => [x, x] as [string, string]),
        ],
        1295,
        505,
        (v) => (cost = v),
      );
    control(
      "排序",
      [
        ["cost_asc", "魔力升序"],
        ["cost_desc", "魔力降序"],
        ["level_asc", "等级升序"],
        ["level_desc", "等级降序"],
        ["quality_asc", "稀有度升序"],
        ["quality_desc", "稀有度降序"],
      ],
      1295,
      category === "cards" ? 565 : 555,
      (v) => (sort = v as DeckSort),
    );
  }
  updateSummary();
  return Object.assign(
    () => {
      const l = loadout(),
        e = errors();
      if (e.length) throw Error(e.join("；"));
      return structuredClone(l);
    },
    {
      setLocked: (value: boolean) => {
        locked = value;
        if (value) cancelDrag();
        select.disabled = value;
        echoSelect.disabled = value;
        echoButton.disabled = value;
        if (value && echoDialog.open) echoDialog.close();
        clear.disabled = value;
        add.disabled = value;
        for (const control of controls) control.disabled = value;
      },
      dispose: () => {
        cancelDrag();
        window.removeEventListener("blur", interruptDrag);
        window.removeEventListener("pagehide", interruptDrag);
        document.removeEventListener("visibilitychange", visibilityDrag);
        observer.disconnect();
        document.removeEventListener("pointerdown", closeMenu);
        document.removeEventListener("keydown", menuEscape);
        panel.remove();
        overview.remove();
      },
    },
  );
}
