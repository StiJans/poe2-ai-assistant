import { useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Check, Copy, ExternalLink, Flag, Pin, RotateCcw, Search, Sparkles, X } from "lucide-react";
import { api } from "../lib/tauri";
import { resolveUiLang, translations, type Lang } from "../i18n";
import type {
  AskAiResult,
  CheckResult,
  CraftPlan,
  CraftStep,
  ItemRarity,
  OverlayEvent,
  PassiveCheckResult,
  RollQuality,
  ScoreFactor,
  TradeEstimate,
  VerdictAction,
} from "../types";

const RARITY_STYLE: Record<ItemRarity, { title: string; topRule: string }> = {
  unique: { title: "text-[#d97732]", topRule: "bg-[#c96824]" },
  rare: { title: "text-[#f2de7e]", topRule: "bg-[#d4b06a]" },
  magic: { title: "text-[#8ea2ff]", topRule: "bg-[#6c82eb]" },
  currency: { title: "text-[#d8c292]", topRule: "bg-[#b89f6d]" },
  gem: { title: "text-[#4ec9b0]", topRule: "bg-[#3aa892]" },
  normal: { title: "text-[#e6e1d6]", topRule: "bg-[#8a8378]" },
  quest: { title: "text-[#6cd485]", topRule: "bg-[#52b369]" },
  unknown: { title: "text-[#e6e1d6]", topRule: "bg-[#6b655c]" },
};

const VERDICT_STYLE: Record<
  VerdictAction,
  { text: string; bar: string; stripBg: string }
> = {
  sell: {
    text: "text-[#63d491]",
    bar: "bg-[#4ec27d]",
    stripBg: "bg-gradient-to-r from-[#12261b] to-[#131318]",
  },
  craft: {
    text: "text-[#ebca7a]",
    bar: "bg-[#d4b06a]",
    stripBg: "bg-gradient-to-r from-[#261f12] to-[#131318]",
  },
  keep: {
    text: "text-[#7db3e6]",
    bar: "bg-[#629cd4]",
    stripBg: "bg-gradient-to-r from-[#131f2b] to-[#131318]",
  },
  trash: {
    text: "text-[#eb6b6b]",
    bar: "bg-[#d65656]",
    stripBg: "bg-gradient-to-r from-[#291416] to-[#131318]",
  },
};

const RANK_PALETTE: Record<
  string,
  {
    fillTop: string;
    fillBot: string;
    rim: string;
    innerRim: string;
    letter: string;
    label: string;
    glow: string;
    accent?: boolean;
  }
> = {
  S: {
    fillTop: "#2b2110",
    fillBot: "#120d06",
    rim: "#ebca78",
    innerRim: "#8a6827",
    letter: "#fae29c",
    label: "#caa553",
    glow: "drop-shadow(0 0 8px rgba(235, 202, 120, 0.38))",
    accent: true,
  },
  A: {
    fillTop: "#152e20",
    fillBot: "#0c1812",
    rim: "#55c484",
    innerRim: "#2b6b46",
    letter: "#8bf5b8",
    label: "#5eb884",
    glow: "drop-shadow(0 0 6px rgba(85, 196, 132, 0.25))",
  },
  B: {
    fillTop: "#152638",
    fillBot: "#0d1621",
    rim: "#5890c9",
    innerRim: "#2d4f73",
    letter: "#9bd0ff",
    label: "#6b9ed1",
    glow: "none",
  },
  C: {
    fillTop: "#201e26",
    fillBot: "#131217",
    rim: "#5b5563",
    innerRim: "#35313b",
    letter: "#c9c2b8",
    label: "#8a837a",
    glow: "none",
  },
  D: {
    fillTop: "#301418",
    fillBot: "#170a0c",
    rim: "#993e46",
    innerRim: "#592227",
    letter: "#f58e8e",
    label: "#bf6767",
    glow: "none",
  },
};

function RankEmblem({ grade, ru }: { grade: string; ru: boolean }) {
  const p = RANK_PALETTE[grade] ?? RANK_PALETTE.C;
  const gradId = `rank-grad-${grade}`;
  return (
    <svg
      width="42"
      height="42"
      viewBox="0 0 42 42"
      className="shrink-0 select-none"
      style={{ filter: p.glow }}
      aria-label={`Rank ${grade}`}
    >
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={p.fillTop} />
          <stop offset="100%" stopColor={p.fillBot} />
        </linearGradient>
      </defs>
      {/* PoE 2 cut-corner octagonal obsidian seal */}
      <polygon
        points="10,2 32,2 40,10 40,32 32,40 10,40 2,32 2,10"
        fill={`url(#${gradId})`}
        stroke={p.rim}
        strokeWidth="1.35"
        strokeLinejoin="miter"
      />
      {/* Inner engraved bevel frame */}
      <polygon
        points="11.4,4.8 30.6,4.8 37.2,11.4 37.2,30.6 30.6,37.2 11.4,37.2 4.8,30.6 4.8,11.4"
        fill="none"
        stroke={p.innerRim}
        strokeWidth="0.85"
      />
      {/* Top & bottom engraved diamond pips on S rank */}
      {p.accent && (
        <>
          <polygon points="21,0.5 23,2.5 21,4.5 19,2.5" fill="#fff0bd" />
          <polygon points="21,37.5 22.6,39.5 21,41.5 19.4,39.5" fill="#d4ab53" />
        </>
      )}
      <text
        x="21"
        y="13.2"
        textAnchor="middle"
        fill={p.label}
        fontSize="6"
        fontWeight="700"
        letterSpacing="1"
        fontFamily="system-ui, -apple-system, sans-serif"
      >
        {ru ? "РАНГ" : "RANK"}
      </text>
      <text
        x="21"
        y="31.5"
        textAnchor="middle"
        fill={p.letter}
        fontSize="21"
        fontWeight="800"
        fontFamily='Georgia, "Palatino Linotype", "Times New Roman", serif'
      >
        {grade}
      </text>
    </svg>
  );
}

const ROLL_ROW: Record<
  RollQuality,
  { stripe: string; text: string; pts: string; rowBg: string }
> = {
  top: {
    stripe: "bg-[#e3be6d]",
    text: "text-[#f2ece1]",
    pts: "text-[#ebca7a]",
    rowBg: "bg-[#211d15]/60",
  },
  good: {
    stripe: "bg-[#55c482]",
    text: "text-[#e0dbd0]",
    pts: "text-[#6ce09b]",
    rowBg: "bg-transparent",
  },
  mid: {
    stripe: "bg-[#6a9fd1]",
    text: "text-[#b8b1a6]",
    pts: "text-[#89b9e6]",
    rowBg: "bg-transparent",
  },
  weak: {
    stripe: "bg-[#38343d]",
    text: "text-[#756f66]",
    pts: "text-[#635d55]",
    rowBg: "bg-transparent",
  },
  penalty: {
    stripe: "bg-[#d95959]",
    text: "text-[#f08b8b]",
    pts: "text-[#f06e6e]",
    rowBg: "bg-[#291416]/70",
  },
};

function stripeTooltipForQuality(q: RollQuality, ru: boolean): string {
  switch (q) {
    case "top":
      return ru ? "Топовый мод для этого слота" : "Top-value mod for this slot";
    case "good":
      return ru ? "Хороший полезный мод" : "Good useful mod";
    case "mid":
      return ru ? "Средний / проходной мод" : "Average / filler mod";
    case "weak":
      return ru ? "Слабый мод (почти не влияет на цену)" : "Weak mod (minimal value impact)";
    case "penalty":
      return ru ? "Штраф или опасный мод" : "Penalty or dangerous mod";
  }
}

function formatWaystoneChip(hl: string, ru: boolean): { label: string; tip: string } {
  const mRarity = hl.match(/^Rarity\s+(\+\d+%)$/i);
  if (mRarity) {
    return {
      label: ru ? `Редкость ${mRarity[1]}` : `Rarity ${mRarity[1]}`,
      tip: ru
        ? "Бонус к редкости выпадающего лута на этой карте"
        : "Increased rarity of items dropped on this Waystone",
    };
  }
  const mWs = hl.match(/^(?:Maps|Waystones)\s+(\+\d+%)$/i);
  if (mWs) {
    return {
      label: ru ? `Путевые ${mWs[1]}` : `Waystones ${mWs[1]}`,
      tip: ru
        ? "Шанс выпадения новых путевых камней на этой карте"
        : "Increased chance to drop more Waystones",
    };
  }
  const mPack = hl.match(/^Pack\s+(\+\d+%)$/i);
  if (mPack) {
    return {
      label: ru ? `Паки ${mPack[1]}` : `Pack ${mPack[1]}`,
      tip: ru
        ? "Увеличение размера групп монстров на карте"
        : "Increased monster pack size on this Waystone",
    };
  }
  const mRev = hl.match(/^Revives\s+(\d+)$/i);
  if (mRev) {
    return {
      label: ru ? `Возрождений: ${mRev[1]}` : `Revives: ${mRev[1]}`,
      tip: ru
        ? "Сколько раз можно возродиться на этой карте"
        : "Available revives for this Waystone",
    };
  }
  return { label: hl, tip: "" };
}

function ModStripe({
  colorClass,
  tooltip,
  below,
}: {
  colorClass: string;
  tooltip: string;
  below?: boolean;
}) {
  return (
    <span className="group/stripe relative -ml-1 flex shrink-0 cursor-help items-center px-1 py-0.5">
      <span className={`h-3.5 w-[3px] rounded-full ${colorClass}`} />
      <span
        className={`pointer-events-none absolute left-0 z-50 w-max max-w-[230px] rounded-[4px] border border-[#3d3745] bg-[#141319] px-2 py-1 text-[11px] font-normal leading-snug text-[#d4cec3] opacity-0 shadow-[0_8px_24px_rgba(0,0,0,0.92)] transition-opacity duration-150 group-hover/stripe:opacity-100 ${
          below ? "top-full mt-1" : "bottom-full mb-1"
        }`}
      >
        {tooltip}
      </span>
    </span>
  );
}

function formatRelativeAge(iso: string, ru: boolean): { text: string; stale: boolean } | null {
  if (!iso) return null;
  const ms = Date.parse(iso);
  if (Number.isNaN(ms)) return null;
  const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (diffSec < 60) return { text: ru ? "<1м" : "<1m", stale: false };
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return { text: ru ? `${mins}м` : `${mins}m`, stale: false };
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return { text: ru ? `${hrs}ч` : `${hrs}h`, stale: false };
  const days = Math.floor(hrs / 24);
  return { text: ru ? `${days}д` : `${days}d`, stale: days >= 3 };
}

function sanitizeCraftText(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const low = trimmed.toLowerCase();
  if (low === "null" || low === "none" || low === "n/a" || low === "na" || low === "-") {
    return null;
  }
  return trimmed;
}

function extractCraftStepCaption(summary: string): string {
  return summary
    .replace(/^(?:Score|Оценка)\s+\d+\s*->\s*\d+\s*\([^)]*\)\s*·\s*/i, "")
    .replace(/\s*·?\s*(?:Score|Оценка)\s+\d+\s*->\s*\d+(?:\s*\([^)]*\))?\s*$/i, "")
    .trim();
}

function CurrencyIcon({ id, url, alt }: { id: string; url?: string | null; alt: string }) {
  const [imgFailed, setImgFailed] = useState(false);
  useEffect(() => {
    setImgFailed(false);
  }, [url]);
  if (url && !imgFailed) {
    return (
      <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[4px] border border-[#383126] bg-[#1c1914] p-0.5 shadow-[inset_0_1px_0_rgba(255,255,255,0.04)]">
        <img
          src={url}
          alt={alt}
          width={22}
          height={22}
          loading="lazy"
          onError={() => setImgFailed(true)}
          className="h-[22px] w-[22px] object-contain drop-shadow-[0_1px_3px_rgba(0,0,0,0.9)]"
        />
      </span>
    );
  }
  const palette: Record<string, { fill: string; rim: string; glyph: string }> = {
    exalt: { fill: "#403116", rim: "#e8c26b", glyph: "E" },
    greater_exalt: { fill: "#4d3812", rim: "#f5d784", glyph: "E+" },
    perfect_exalt: { fill: "#574011", rim: "#fff0b3", glyph: "E★" },
    sinistral_exalt: { fill: "#3b171b", rim: "#e39a5f", glyph: "P" },
    dextral_exalt: { fill: "#17273b", rim: "#72b0eb", glyph: "S" },
    whittling: { fill: "#381523", rim: "#e36b8b", glyph: "W" },
    fracturing: { fill: "#183336", rim: "#63d9e0", glyph: "F" },
    essence: { fill: "#162d3d", rim: "#66c7ff", glyph: "✦" },
    regal: { fill: "#1a2845", rim: "#8ab8ff", glyph: "R" },
    greater_regal: { fill: "#1a2845", rim: "#8ab8ff", glyph: "R+" },
    chaos: { fill: "#362519", rim: "#e39864", glyph: "C" },
    annul: { fill: "#2e1a2e", rim: "#d48ee6", glyph: "×" },
    divine: { fill: "#3d3316", rim: "#f5df8a", glyph: "D" },
    alchemy: { fill: "#3b2e13", rim: "#e0b85c", glyph: "A" },
    augment: { fill: "#17293b", rim: "#72a8e3", glyph: "+" },
    transmute: { fill: "#17293b", rim: "#72a8e3", glyph: "T" },
    artificer: { fill: "#2b2722", rim: "#bfb39f", glyph: "◇" },
    whetstone: { fill: "#2b2824", rim: "#c4b6a1", glyph: "Q" },
    scrap: { fill: "#2b2824", rim: "#c4b6a1", glyph: "Q" },
    anoint: { fill: "#2e1a36", rim: "#c785eb", glyph: "OIL" },
    vaal: { fill: "#3d1216", rim: "#f05b63", glyph: "V" },
    rune: { fill: "#192d2e", rim: "#69c7bf", glyph: "◈" },
  };
  const p = palette[id] ?? { fill: "#2a2620", rim: "#c9b385", glyph: "•" };
  return (
    <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[4px] border border-[#383126] bg-[#1c1914]">
      <span
        className="flex h-5 w-5 items-center justify-center rounded-full border font-mono text-[9px] font-bold leading-none"
        style={{ backgroundColor: p.fill, borderColor: p.rim, color: p.rim }}
        aria-hidden="true"
      >
        {p.glyph}
      </span>
    </span>
  );
}

function shortenPresenceLabel(text: string): string {
  if (/^Allies in your Presence (?:have|deal) /i.test(text)) {
    return text.replace(/^Allies in your Presence (?:have|deal) /i, "Allies: ");
  }
  if (/^Allies in your Presence /i.test(text)) {
    return text.replace(/^Allies in your Presence /i, "Allies: ");
  }
  if (/^Союзники в вашем присутствии (?:имеют|наносят) /i.test(text)) {
    return text.replace(/^Союзники в вашем присутствии (?:имеют|наносят) /i, "Союзники: ");
  }
  if (/^Союзники в вашем присутствии /i.test(text)) {
    return text.replace(/^Союзники в вашем присутствии /i, "Союзники: ");
  }
  return text;
}

function isEleResFilterLabel(label: string): boolean {
  const low = label.toLowerCase();
  if (
    low.includes("chaos") ||
    low.includes("хаос") ||
    low.includes("maximum") ||
    low.includes("максим") ||
    low.includes("allies") ||
    low.includes("союзник") ||
    low.includes("minion") ||
    low.includes("приспешник") ||
    low.includes("penetr") ||
    low.includes("пробива")
  ) {
    return false;
  }
  return (
    low.includes("all elemental resistances") ||
    low.includes("сопротивлению всем стихиям") ||
    low.includes("fire resistance") ||
    low.includes("cold resistance") ||
    low.includes("lightning resistance") ||
    low.includes("сопротивлению огню") ||
    low.includes("сопротивлению холоду") ||
    low.includes("сопротивлению молнии")
  );
}

interface SingleNumStat {
  template: string;
  value: number;
  buildLabel: (sum: number) => string;
}

function parseSingleNumberStat(label: string): SingleNumStat | null {
  const matches = [...label.matchAll(/[0-9]+(?:\.[0-9]+)?/g)];
  if (matches.length !== 1) return null;
  const m = matches[0];
  if (m.index === undefined) return null;
  const val = Number.parseFloat(m[0]);
  if (!Number.isFinite(val)) return null;
  const prefix = label.slice(0, m.index);
  const suffix = label.slice(m.index + m[0].length);
  const template = `${prefix}#${suffix}`.toLowerCase().replace(/\s+/g, " ").trim();
  const buildLabel = (sum: number) => {
    const rounded = Number.isInteger(sum) ? `${sum}` : `${Math.round(sum * 10) / 10}`;
    return `${prefix}${rounded}${suffix}`;
  };
  return { template, value: val, buildLabel };
}

interface DisplayModRow {
  factor: ScoreFactor;
  /** Primary original mod text used for Trade filter selection */
  tradeKey: string;
  /** All original mod texts represented by this row (1 for normal, 2+ for merged pure+hybrid) */
  allKeys: string[];
  /** Individual component ScoreFactors when 2+ mods were merged (e.g. pure + hybrid Spell Dmg / Mana) */
  parts: ScoreFactor[];
}

function mergeDuplicateModFactors(
  factors: ScoreFactor[],
  itemModSet: Set<string>
): DisplayModRow[] {
  const qualityRank: Record<RollQuality, number> = {
    top: 4,
    good: 3,
    mid: 2,
    penalty: 1,
    weak: 0,
  };
  const byTemplate = new Map<string, number>();
  const rows: DisplayModRow[] = [];

  for (const f of factors) {
    const canMerge =
      itemModSet.has(f.label) &&
      f.affix_kind !== "implicit" &&
      f.points >= 0;
    const parsed = canMerge ? parseSingleNumberStat(f.label) : null;
    if (parsed && byTemplate.has(parsed.template)) {
      const idx = byTemplate.get(parsed.template)!;
      const existing = rows[idx];
      const existingParsed = parseSingleNumberStat(existing.factor.label);
      const nextSum = (existingParsed?.value ?? 0) + parsed.value;
      const nextParts = [...existing.parts, f];
      const bestQuality =
        qualityRank[f.quality] > qualityRank[existing.factor.quality]
          ? f.quality
          : existing.factor.quality;
      const sumMin =
        existing.factor.min_value != null && f.min_value != null
          ? existing.factor.min_value + f.min_value
          : existing.factor.min_value ?? f.min_value ?? null;
      const sumMax =
        existing.factor.max_value != null && f.max_value != null
          ? existing.factor.max_value + f.max_value
          : existing.factor.max_value ?? f.max_value ?? null;
      const combinedRollPct =
        sumMin != null && sumMax != null && sumMax > sumMin
          ? Math.round(Math.max(0, Math.min(1, (nextSum - sumMin) / (sumMax - sumMin))) * 100)
          : existing.factor.roll_pct ?? f.roll_pct ?? null;

      // Prefer non-hybrid part as primary Trade mod key (trade_api sums all matching stats automatically)
      const nextTradeKey =
        existing.parts[0]?.is_hybrid && !f.is_hybrid ? f.label : existing.tradeKey;

      rows[idx] = {
        tradeKey: nextTradeKey,
        allKeys: [...existing.allKeys, f.label],
        parts: nextParts,
        factor: {
          ...existing.factor,
          label: parsed.buildLabel(nextSum),
          points: existing.factor.points + f.points,
          quality: bestQuality,
          min_value: sumMin,
          max_value: sumMax,
          roll_pct: combinedRollPct,
          tier_bands: [],
        },
      };
    } else {
      if (parsed) {
        byTemplate.set(parsed.template, rows.length);
      }
      rows.push({
        factor: f,
        tradeKey: f.label,
        allKeys: [f.label],
        parts: [f],
      });
    }
  }
  return rows;
}

function AffixTierBadge({
  tier,
  affixKind,
  mergedParts,
  itemIlvl,
  ru,
  below,
}: {
  tier: number | null;
  affixKind?: string | null;
  mergedParts?: ScoreFactor[];
  itemIlvl?: number | null;
  ru: boolean;
  below?: boolean;
}) {
  if (mergedParts && mergedParts.length > 1) {
    const hasPrefix = mergedParts.some((p) => p.affix_kind === "prefix");
    const hasSuffix = mergedParts.some((p) => p.affix_kind === "suffix");
    const isMixed = hasPrefix && hasSuffix;
    const isPrefix = !isMixed && hasPrefix;
    const isSuffix = !isMixed && hasSuffix;
    const borderCls = isPrefix
      ? "border-[#5c4a2a]"
      : isSuffix
        ? "border-[#2f4b6b]"
        : "border-[#4b4354]";
    const leftCls = isPrefix
      ? "bg-[#302514] text-[#f0cf82]"
      : isSuffix
        ? "bg-[#152436] text-[#8bc2f5]"
        : "bg-[#24202b] text-[#d6cfe0]";
    const divCls = isPrefix
      ? "border-[#5c4a2a]"
      : isSuffix
        ? "border-[#2f4b6b]"
        : "border-[#4b4354]";
    const sideLabel = isMixed ? "P+S" : isPrefix ? "P" : isSuffix ? "S" : "";
    const tiersText = mergedParts
      .map((p) => (p.tier !== null ? `T${p.tier}` : "?"))
      .join("+");
    const fmtBound = (n?: number | null, avg?: boolean) =>
      n == null ? undefined : avg ? `~${Math.round(n)}` : Number.isInteger(n) ? `${n}` : `${Math.round(n * 10) / 10}`;

    return (
      <span className="group/aff relative inline-flex shrink-0 items-center cursor-help">
        <span
          className={`inline-flex h-[16px] items-center overflow-hidden rounded-[3px] border ${borderCls} bg-[#1c1a20] font-mono text-[9.5px] font-bold tabular-nums leading-none`}
        >
          {sideLabel && (
            <span className={`inline-flex h-full items-center px-1 ${leftCls}`}>{sideLabel}</span>
          )}
          <span className={`${sideLabel ? `border-l ${divCls}` : ""} inline-flex h-full items-center px-1 text-[#e3dcd0]`}>
            {tiersText}
          </span>
        </span>
        <div
          className={`pointer-events-none absolute left-0 z-50 w-[335px] rounded-[4px] border border-[#3d3745] bg-[#141319] p-2 text-[11px] font-normal leading-snug text-[#d4cec3] opacity-0 shadow-[0_12px_32px_rgba(0,0,0,0.95)] transition-opacity duration-150 group-hover/aff:opacity-100 ${
            below ? "top-full mt-1" : "bottom-full mb-1"
          }`}
        >
          <div className="mb-1.5 flex items-center justify-between border-b border-[#272430] pb-1 text-[10px] font-semibold uppercase tracking-wider text-[#9c958a]">
            <span>
              {ru
                ? `Составной стат (${mergedParts.length} аффикса)`
                : `Combined stat (${mergedParts.length} affixes)`}
            </span>
          </div>
          <div className="space-y-1.5">
            {mergedParts.map((part, pi) => {
              const pIsP = part.affix_kind === "prefix";
              const pIsS = part.affix_kind === "suffix";
              return (
                <div key={pi} className="flex items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-1">
                    <span
                      className={`shrink-0 rounded-[2px] border px-1 py-[1px] font-mono text-[9px] font-bold leading-none ${
                        pIsP
                          ? "border-[#5c4a2a] bg-[#2a2214] text-[#f0cf82]"
                          : pIsS
                            ? "border-[#2f4b6b] bg-[#142233] text-[#8bc2f5]"
                            : "border-[#3a3642] bg-[#1d1c22] text-[#cfc9be]"
                      }`}
                    >
                      {pIsP ? "P" : pIsS ? "S" : ""}
                      {part.tier !== null ? `T${part.tier}` : ""}
                    </span>
                    {part.is_hybrid && (
                      <span className="shrink-0 rounded bg-[#25222c] px-1 py-[1px] text-[9px] text-[#9c958a]">
                        {ru ? "гиб." : "hyb."}
                      </span>
                    )}
                    <span className="truncate text-[11px] text-[#e3ddd2]">{part.label}</span>
                  </div>
                  {part.roll_pct != null && (
                    <span className="shrink-0">
                      <RollFloatBar
                        pct={part.roll_pct}
                        minLabel={fmtBound(part.min_value, part.is_avg_bounds)}
                        maxLabel={fmtBound(part.max_value, part.is_avg_bounds)}
                        tierBands={part.tier_bands}
                        activeTier={part.tier}
                        itemIlvl={itemIlvl ?? null}
                        isAvgBounds={part.is_avg_bounds}
                        allowGold={part.quality !== "weak"}
                      />
                    </span>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      </span>
    );
  }

  if (affixKind === "enchant") {
    return (
      <span className="group/aff relative inline-flex shrink-0 items-center cursor-help">
        <span className="inline-flex h-[16px] items-center rounded-[3px] border border-[#4b3863] bg-[#20182b] px-1 font-mono text-[9.5px] font-medium leading-none text-[#cca3f5]">
          {ru ? "улуч." : "ench."}
        </span>
        <span
          className={`pointer-events-none absolute left-0 z-50 w-max max-w-[200px] rounded-[4px] border border-[#3d3745] bg-[#141319] px-2 py-1 text-[11px] font-normal leading-snug text-[#d4cec3] opacity-0 shadow-[0_8px_24px_rgba(0,0,0,0.92)] transition-opacity duration-150 group-hover/aff:opacity-100 ${
            below ? "top-full mt-1" : "bottom-full mb-1"
          }`}
        >
          {ru ? "Зачарование / Помазание" : "Enchant / Anoint modifier"}
        </span>
      </span>
    );
  }

  if (affixKind === "implicit") {
    return (
      <span className="group/aff relative inline-flex shrink-0 items-center cursor-help">
        <span className="inline-flex h-[16px] items-center rounded-[3px] border border-[#3a3642] bg-[#1e1c24] px-1 font-mono text-[9.5px] font-medium leading-none text-[#a8a196]">
          {ru ? "собств." : "impl."}
        </span>
        <span
          className={`pointer-events-none absolute left-0 z-50 w-max max-w-[200px] rounded-[4px] border border-[#3d3745] bg-[#141319] px-2 py-1 text-[11px] font-normal leading-snug text-[#d4cec3] opacity-0 shadow-[0_8px_24px_rgba(0,0,0,0.92)] transition-opacity duration-150 group-hover/aff:opacity-100 ${
            below ? "top-full mt-1" : "bottom-full mb-1"
          }`}
        >
          {ru ? "Собственное свойство базы" : "Base item implicit modifier"}
        </span>
      </span>
    );
  }

  const isPrefix = affixKind === "prefix";
  const isSuffix = affixKind === "suffix";
  if (tier === null && !isPrefix && !isSuffix) return null;

  const tip = isPrefix
    ? ru
      ? tier !== null
        ? `Префикс · Тир ${tier}`
        : "Префикс"
      : tier !== null
        ? `Prefix · Tier ${tier}`
        : "Prefix"
    : isSuffix
      ? ru
        ? tier !== null
          ? `Суффикс · Тир ${tier}`
          : "Суффикс"
        : tier !== null
          ? `Suffix · Tier ${tier}`
          : "Suffix"
      : ru
        ? `Тир ${tier}`
        : `Tier ${tier}`;

  if (isPrefix || isSuffix) {
    const borderCls = isPrefix ? "border-[#5c4a2a]" : "border-[#2f4b6b]";
    const leftCls = isPrefix
      ? "bg-[#302514] text-[#f0cf82]"
      : "bg-[#152436] text-[#8bc2f5]";
    const divCls = isPrefix ? "border-[#5c4a2a]" : "border-[#2f4b6b]";
    return (
      <span className="group/aff relative inline-flex shrink-0 items-center cursor-help">
        <span
          className={`inline-flex h-[16px] items-center overflow-hidden rounded-[3px] border ${borderCls} bg-[#1c1a20] font-mono text-[10px] font-bold tabular-nums leading-none`}
        >
          <span className={`inline-flex h-full items-center px-1 ${leftCls}`}>{isPrefix ? "P" : "S"}</span>
          {tier !== null && (
            <span className={`inline-flex h-full items-center border-l ${divCls} px-1 text-[#e3dcd0]`}>T{tier}</span>
          )}
        </span>
        <span
          className={`pointer-events-none absolute left-0 z-50 w-max rounded-[4px] border border-[#3d3745] bg-[#141319] px-2 py-1 text-[11px] font-normal leading-snug text-[#d4cec3] opacity-0 shadow-[0_8px_24px_rgba(0,0,0,0.92)] transition-opacity duration-150 group-hover/aff:opacity-100 ${
            below ? "top-full mt-1" : "bottom-full mb-1"
          }`}
        >
          {tip}
        </span>
      </span>
    );
  }

  return (
    <span className="w-[24px] shrink-0 rounded bg-[#2a241b] py-0.5 text-center font-mono text-[10px] font-bold tabular-nums leading-none text-[#e9c983]">
      T{tier}
    </span>
  );
}

function TradePillTip({
  tip,
  children,
}: {
  tip: string;
  children: React.ReactNode;
}) {
  return (
    <span className="group/tptip relative inline-flex">
      {children}
      <span className="pointer-events-none absolute bottom-full right-0 z-50 mb-1.5 w-max max-w-[230px] rounded-[4px] border border-[#3d3745] bg-[#141319] px-2 py-1 text-[11px] font-normal leading-snug text-[#d4cec3] opacity-0 shadow-[0_8px_24px_rgba(0,0,0,0.92)] transition-opacity duration-150 group-hover/tptip:opacity-100">
        {tip}
      </span>
    </span>
  );
}

function HeaderIconTip({
  tip,
  children,
}: {
  tip: string;
  children: React.ReactNode;
}) {
  return (
    <span className="group/htip relative inline-flex">
      {children}
      <span className="pointer-events-none absolute right-0 top-full z-50 mt-1.5 w-max max-w-[200px] rounded-[4px] border border-[#3d3745] bg-[#141319] px-2 py-1 text-[11px] font-normal leading-snug text-[#d4cec3] opacity-0 shadow-[0_8px_24px_rgba(0,0,0,0.92)] transition-opacity duration-150 group-hover/htip:opacity-100">
        {tip}
      </span>
    </span>
  );
}

function CraftPlanBlock({
  plan,
  ru,
  fmtPrice,
}: {
  plan: CraftPlan;
  ru: boolean;
  fmtPrice: (ex: number) => string;
}) {
  const [expanded, setExpanded] = useState(false);
  const adv = plan.advanced ?? [];

  const renderStep = (step: CraftStep, idx: number, isAdv: boolean) => {
    const tagStyle: Record<string, string> = {
      P: "border-[#5c4a2a] bg-[#2a2214] text-[#f0cf82]",
      S: "border-[#2f4b6b] bg-[#142233] text-[#8bc2f5]",
      Q: "border-[#2d523d] bg-[#13291d] text-[#78e0a1]",
      R: "border-[#2f5252] bg-[#132626] text-[#7ed6cf]",
      A: "border-[#4b3863] bg-[#20182b] text-[#cca3f5]",
      O: "border-[#63364b] bg-[#291520] text-[#f2a0c2]",
      F: "border-[#593232] bg-[#261414] text-[#f08b8b]",
    };
    const tagLabels: Record<string, [string, string]> = {
      P: ["Префикс", "Prefix"],
      S: ["Суффикс", "Suffix"],
      Q: ["Качество", "Quality"],
      R: ["Гнёзда", "Sockets"],
      A: ["Крафт", "Craft"],
      O: ["Омен", "Omen"],
      F: ["Финал", "Finish"],
    };
    const tCls = tagStyle[step.tag] ?? "border-[#3a3642] bg-[#1d1c22] text-[#cfc9be]";
    const tText = (tagLabels[step.tag] ?? [step.tag, step.tag])[ru ? 0 : 1];

    return (
      <div
        key={`${isAdv ? "a" : "p"}-${idx}`}
        className="group/cstep relative flex cursor-help items-center gap-2.5 rounded-[4px] bg-[#1a1814]/80 px-2 py-1.5 transition hover:bg-[#221f19]"
      >
        <CurrencyIcon id={step.currency_id} url={step.icon_url} alt={step.currency_name} />
        <div className="min-w-0 flex-1">
          <div className="flex items-center justify-between gap-2">
            <div className="flex min-w-0 items-center gap-1.5">
              <span className="truncate text-[12px] font-semibold leading-tight text-[#f2e2b6]">
                {step.currency_name}
              </span>
              <span
                className={`shrink-0 rounded border px-1.5 py-[1px] text-[9.5px] font-semibold leading-none ${tCls}`}
              >
                {tText}
              </span>
            </div>
            <div className="flex shrink-0 items-center gap-1.5">
              {step.hit_pct != null && step.hit_pct >= 1 && (
                <span
                  className={`rounded border px-1.5 py-[1px] font-mono text-[10px] font-semibold tabular-nums leading-none ${
                    step.hit_pct >= 25
                      ? "border-[#2a543c] bg-[#12261b] text-[#78e0a1]"
                      : step.hit_pct >= 12
                        ? "border-[#544425] bg-[#241d11] text-[#e9c983]"
                        : "border-[#38343e] bg-[#1b1a20] text-[#b5afa5]"
                  }`}
                >
                  {step.hit_approx ? "~" : ""}
                  {step.hit_pct >= 10 ? Math.round(step.hit_pct) : step.hit_pct.toFixed(1)}%{" "}
                  {ru ? "шанс" : "hit"}
                </span>
              )}
              {step.price_ex != null && step.price_ex > 0 && (
                <span className="font-mono text-[11px] font-medium tabular-nums text-[#b8ae9e]">
                  {fmtPrice(step.price_ex)}
                </span>
              )}
            </div>
          </div>
          <div className="mt-0.5 truncate text-[11.5px] leading-snug text-[#b8b1a5]">
            {step.text}
          </div>
        </div>
        {step.tooltip && (
          <div className="pointer-events-none absolute bottom-full left-0 z-50 mb-1.5 w-max max-w-[300px] rounded-[4px] border border-[#3d3745] bg-[#141319] px-2.5 py-1.5 text-[11px] font-normal leading-snug text-[#d4cec3] opacity-0 shadow-[0_10px_28px_rgba(0,0,0,0.95)] transition-opacity duration-150 group-hover/cstep:opacity-100">
            <div className="font-semibold text-[#f0d590]">
              {step.currency_name}
              {step.price_ex != null && step.price_ex > 0 ? ` (${fmtPrice(step.price_ex)})` : ""}
            </div>
            <div className="mt-0.5 text-[#c7c0b4]">{step.tooltip}</div>
          </div>
        )}
      </div>
    );
  };

  return (
    <div className="space-y-1.5 rounded-[3px] border border-[#332c20] bg-[#161411] px-2.5 py-2">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[10px] font-bold uppercase tracking-wider text-[#b59c6a]">
          {ru ? "Крафт и шаги" : "Craft & Next Steps"}
        </span>
        {adv.length > 0 && (
          <button
            type="button"
            onClick={() => setExpanded((v) => !v)}
            className="text-[10.5px] font-semibold text-[#e9c983] hover:underline"
          >
            {expanded
              ? ru
                ? "Скрыть омены ▲"
                : "Hide omens ▲"
              : ru
                ? `Омены и ещё (${adv.length}) ▾`
                : `Omens & more (${adv.length}) ▾`}
          </button>
        )}
      </div>
      <div className="space-y-1.5">
        {plan.primary.map((s, i) => renderStep(s, i, false))}
        {expanded && adv.length > 0 && (
          <div className="space-y-1.5 border-t border-[#2a241b] pt-1.5">
            {adv.map((s, i) => renderStep(s, i, true))}
          </div>
        )}
      </div>
    </div>
  );
}

function TradeCheckbox({
  checked,
  onChange,
  title,
}: {
  checked: boolean;
  onChange: () => void;
  title?: string;
}) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={checked}
      title={title}
      onClick={(e) => {
        e.stopPropagation();
        onChange();
      }}
      className={`flex h-3.5 w-3.5 shrink-0 items-center justify-center rounded-[3px] border transition ${
        checked
          ? "border-[#d4b06a] bg-[#d4b06a] text-[#14110c]"
          : "border-[#46414f] bg-[#18171e] text-transparent hover:border-[#8f794b]"
      }`}
    >
      {checked && (
        <svg viewBox="0 0 12 12" className="h-2.5 w-2.5" fill="none">
          <path
            d="M2.2 6.3L4.8 8.8L9.8 3.2"
            stroke="currentColor"
            strokeWidth="2"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      )}
    </button>
  );
}

const startOverlayDrag = (e: React.MouseEvent) => {
  if (e.button !== 0) return;
  if ((e.target as HTMLElement).closest("button, input, a")) return;
  void getCurrentWindow().startDragging();
};

export function OverlayWindow() {
  const [lang, setLang] = useState<Lang>(() => resolveUiLang("auto"));
  const [event, setEvent] = useState<OverlayEvent | null>(null);
  const [eventSeq, setEventSeq] = useState(0);
  const [pinned, setPinned] = useState(false);
  const [hovered, setHovered] = useState(false);
  const [mouseMoved, setMouseMoved] = useState(false);
  const [tradeBusy, setTradeBusy] = useState(false);
  const [closing, setClosing] = useState(false);
  const pinnedRef = useRef(false);
  const fadeTimerRef = useRef<number | null>(null);
  const lastEventAtRef = useRef<number>(0);

  const t = translations[lang];

  const clearFadeTimer = () => {
    if (fadeTimerRef.current !== null) {
      window.clearTimeout(fadeTimerRef.current);
      fadeTimerRef.current = null;
    }
  };

  const dismissWithFade = (unpin = false) => {
    if (unpin) {
      pinnedRef.current = false;
      setPinned(false);
      void api.setOverlayPinned(false);
    }
    setClosing(true);
    clearFadeTimer();
    fadeTimerRef.current = window.setTimeout(() => {
      fadeTimerRef.current = null;
      void api.hideOverlay().finally(() => {
        // Never leave the hidden WebView stuck at opacity-0 for the next show()
        setClosing(false);
      });
    }, 130);
  };

  const togglePin = () => {
    setPinned((prev) => {
      const next = !prev;
      pinnedRef.current = next;
      void api.setOverlayPinned(next);
      return next;
    });
  };

  useEffect(() => {
    void api.getSettings().then((p) => {
      setLang(resolveUiLang(p.settings.ui_language));
    });

    let disposed = false;
    let unlistenEvent: (() => void) | null = null;
    let unlistenDismiss: (() => void) | null = null;
    let unlistenMouseMoved: (() => void) | null = null;
    let unlistenCacheCleared: (() => void) | null = null;
    let unlistenCraftLogUpdated: (() => void) | null = null;

    const applyIncomingEvent = (payload: OverlayEvent) => {
      if (disposed) return;
      lastEventAtRef.current = Date.now();
      clearFadeTimer();
      setClosing(false);
      setTradeBusy(false);
      setHovered(false);
      setMouseMoved(false);
      setEventSeq((n) => n + 1);
      setEvent(payload);
      if (payload.status === "result" || payload.status === "passive") {
        void api.getSettings().then((p) => {
          if (disposed) return;
          if (p.settings.ui_language === "auto" && payload.status === "result") {
            setLang(payload.result.item.locale === "ru" ? "ru" : "en");
          } else {
            setLang(resolveUiLang(p.settings.ui_language));
          }
        });
      }
    };

    void api
      .onOverlayEvent(applyIncomingEvent)
      .then((fn) => {
        if (disposed) {
          fn();
          return;
        }
        unlistenEvent = fn;
        // Hydrate if an event was emitted right before the WebView finished attaching listeners.
        void api.getLastOverlayEvent().then((cached) => {
          if (!disposed && cached && lastEventAtRef.current === 0) {
            applyIncomingEvent(cached);
          }
        });
      });

    void api
      .onOverlayDismiss(() => {
        if (disposed) return;
        // Ignore stale dismiss events racing with a freshly opened overlay.
        if (Date.now() - lastEventAtRef.current < 220) {
          return;
        }
        if (!pinnedRef.current) {
          dismissWithFade(false);
        }
      })
      .then((fn) => {
        if (disposed) {
          fn();
          return;
        }
        unlistenDismiss = fn;
      });

    void api
      .onOverlayMouseMoved(() => {
        if (!disposed) setMouseMoved(true);
      })
      .then((fn) => {
        if (disposed) {
          fn();
          return;
        }
        unlistenMouseMoved = fn;
      });

    void api
      .onCacheCleared(() => {
        if (disposed) return;
        aiSessionCache.clear();
        tradeSessionCache.clear();
        setEventSeq((n) => n + 1);
        setEvent((prev) =>
          prev && prev.status === "result"
            ? {
                ...prev,
                result: {
                  ...prev.result,
                  craft_diff: null,
                  craft_steps: [],
                },
              }
            : prev
        );
      })
      .then((fn) => {
        if (disposed) {
          fn();
          return;
        }
        unlistenCacheCleared = fn;
      });

    void api
      .onCraftLogUpdated(() => {
        if (disposed) return;
        void api.getCraftLog().then((sessions) => {
          if (disposed || sessions.length > 0) return;
          setEvent((prev) =>
            prev && prev.status === "result"
              ? {
                  ...prev,
                  result: {
                    ...prev.result,
                    craft_diff: null,
                    craft_steps: [],
                  },
                }
              : prev
          );
        }).catch(() => {});
      })
      .then((fn) => {
        if (disposed) {
          fn();
          return;
        }
        unlistenCraftLogUpdated = fn;
      });

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        dismissWithFade(true);
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      disposed = true;
      clearFadeTimer();
      window.removeEventListener("keydown", onKeyDown);
      if (unlistenEvent) unlistenEvent();
      if (unlistenDismiss) unlistenDismiss();
      if (unlistenMouseMoved) unlistenMouseMoved();
      if (unlistenCacheCleared) unlistenCacheCleared();
      if (unlistenCraftLogUpdated) unlistenCraftLogUpdated();
    };
  }, []);

  const effectiveHideSeconds = (() => {
    if (!event) return 0;
    if (event.status === "error") return 3;
    if (event.status === "result") {
      if (event.auto_hide_seconds <= 0) return 0;
      if (event.result.verdict.action === "trash") {
        return Math.min(event.auto_hide_seconds, 4);
      }
      return event.auto_hide_seconds;
    }
    if (event.status === "passive") return event.auto_hide_seconds;
    return 0;
  })();

  const needsMovement = event?.status === "result" || event?.status === "passive";
  const timerRunning = Boolean(
    event &&
      !closing &&
      !pinned &&
      !hovered &&
      !tradeBusy &&
      (!needsMovement || mouseMoved) &&
      effectiveHideSeconds > 0
  );

  useEffect(() => {
    if (!timerRunning) return;
    const id = window.setTimeout(() => {
      dismissWithFade(false);
    }, effectiveHideSeconds * 1000);
    return () => window.clearTimeout(id);
  }, [timerRunning, effectiveHideSeconds, eventSeq]);

  if (!event) {
    return <div className="h-full w-full bg-transparent" />;
  }

  return (
    <div
      className="h-full w-full p-1.5 bg-transparent"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !pinned) {
          dismissWithFade(false);
        }
      }}
      onContextMenu={(e) => {
        if (!window.getSelection()?.toString().trim()) {
          e.preventDefault();
        }
      }}
    >
      <div
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => {
          setHovered(false);
          setMouseMoved(true);
        }}
        className={`max-h-full transition-all duration-150 ease-out origin-top-left ${
          closing ? "pointer-events-none opacity-0 scale-[0.985]" : "opacity-100 scale-100"
        }`}
      >
        {event.status === "loading" && (
          <div
            onMouseDown={startOverlayDrag}
            data-tauri-drag-region
            className="cursor-grab active:cursor-grabbing overflow-hidden rounded-[5px] border border-[#4a3f2d] bg-[#101014]/96 shadow-2xl"
          >
            <div className="h-[3px] w-full bg-[#d4b06a]" />
            <div className="flex items-center justify-between gap-2 px-4 py-3">
              <span className="truncate text-sm font-medium text-[#e9c983]">
                {event.item_name ? `${event.item_name}: ${t.analyzing}` : t.analyzing}
              </span>
              <button
                onClick={() => dismissWithFade(true)}
                className="rounded p-1 text-[#7a7369] hover:bg-[#232128] hover:text-[#ece7dc]"
                title={t.close}
              >
                <X className="h-4 w-4" />
              </button>
            </div>
          </div>
        )}

        {event.status === "error" && (
          <div
            onMouseDown={startOverlayDrag}
            data-tauri-drag-region
            className="cursor-grab active:cursor-grabbing overflow-hidden rounded-[5px] border border-[#7a363c] bg-[#120e10]/96 shadow-2xl"
          >
            <div className="h-[3px] w-full bg-[#d65656]" />
            <div className="flex items-start justify-between gap-2 px-4 py-3 text-[13px] text-[#f29191]">
              <span>{event.message}</span>
              <button
                onClick={() => dismissWithFade(true)}
                className="rounded p-1 text-[#7a7369] hover:text-[#ece7dc]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>
            <AutoHideBar
              running={timerRunning}
              visible={!pinned && effectiveHideSeconds > 0}
              durationMs={effectiveHideSeconds * 1000}
              resetKey={eventSeq}
              colorClass="bg-[#d65656]"
            />
          </div>
        )}

        {event.status === "result" && (
          <ResultCard
            key={`${eventSeq}-${event.result.item.raw_text}`}
            result={event.result}
            minThreshold={event.min_value_exalted}
            pinned={pinned}
            onTogglePin={togglePin}
            onClose={() => dismissWithFade(true)}
            onTradeBusyChange={setTradeBusy}
            timerRunning={timerRunning}
            timerVisible={!pinned && effectiveHideSeconds > 0}
            timerDurationMs={effectiveHideSeconds * 1000}
            timerResetKey={eventSeq}
            t={t}
          />
        )}
        {event.status === "passive" && (
          <PassiveNodeCard
            data={event.result}
            pinned={pinned}
            onTogglePin={togglePin}
            onClose={() => dismissWithFade(true)}
            timerRunning={timerRunning}
            timerVisible={!pinned && effectiveHideSeconds > 0}
            timerDurationMs={effectiveHideSeconds * 1000}
            timerResetKey={eventSeq}
            t={t}
          />
        )}
      </div>
    </div>
  );
}

function AutoHideBar({
  running,
  visible,
  durationMs,
  resetKey,
  colorClass,
}: {
  running: boolean;
  visible: boolean;
  durationMs: number;
  resetKey: number;
  colorClass: string;
}) {
  const [shrunk, setShrunk] = useState(false);

  useEffect(() => {
    if (!running || !visible || durationMs <= 0) {
      setShrunk(false);
      return;
    }
    setShrunk(false);
    let raf2 = 0;
    const raf1 = window.requestAnimationFrame(() => {
      raf2 = window.requestAnimationFrame(() => setShrunk(true));
    });
    return () => {
      window.cancelAnimationFrame(raf1);
      if (raf2) window.cancelAnimationFrame(raf2);
    };
  }, [running, visible, durationMs, resetKey]);

  if (!visible) return null;

  return (
    <div className="h-[2px] w-full shrink-0 bg-[#1a181f] overflow-hidden">
      <div
        className={`h-full w-full origin-left ${colorClass} ${running ? "opacity-75" : "opacity-30"}`}
        style={{
          transform: shrunk ? "scaleX(0)" : "scaleX(1)",
          transition:
            running && shrunk
              ? `transform ${durationMs}ms linear`
              : "transform 160ms ease-out, opacity 160ms ease-out",
        }}
      />
    </div>
  );
}

function PassiveNodeCard({
  data,
  pinned,
  onTogglePin,
  onClose,
  timerRunning,
  timerVisible,
  timerDurationMs,
  timerResetKey,
  t,
}: {
  data: PassiveCheckResult;
  pinned: boolean;
  onTogglePin: () => void;
  onClose: () => void;
  timerRunning: boolean;
  timerVisible: boolean;
  timerDurationMs: number;
  timerResetKey: number;
  t: (typeof translations)[Lang];
}) {
  const { report, verdict_text, ocr_engine, from_ai, latency_ms } = data;
  const [copied, setCopied] = useState(false);

  const handleCopyPassive = () => {
    const lines = [
      `${report.node_name} (${report.points_cost} pt)`,
      `DPS: ${report.dps_delta_pct >= 0 ? "+" : ""}${report.dps_delta_pct.toFixed(1)}% (${report.dps_per_point >= 0 ? "+" : ""}${report.dps_per_point.toFixed(1)}%/pt) | EHP: ${report.ehp_delta_pct >= 0 ? "+" : ""}${report.ehp_delta_pct.toFixed(1)}%`,
      verdict_text,
      ...report.stats.map((s) => `• ${s}`),
    ];
    void navigator.clipboard.writeText(lines.join("\n"));
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1400);
  };
  const recMap = {
    take: {
      label: t.passiveTake,
      text: "text-[#63d491]",
      strip: "bg-gradient-to-r from-[#12261b] to-[#131318]",
    },
    situational: {
      label: t.passiveSituational,
      text: "text-[#ebca7a]",
      strip: "bg-gradient-to-r from-[#261f12] to-[#131318]",
    },
    skip: {
      label: t.passiveSkip,
      text: "text-[#eb6b6b]",
      strip: "bg-gradient-to-r from-[#291416] to-[#131318]",
    },
  };
  const rec = recMap[report.recommendation] ?? recMap.situational;

  return (
    <div className="flex max-h-[calc(100vh-12px)] flex-col overflow-hidden rounded-[5px] border border-[#40382d] bg-[#101014]/96 shadow-[0_16px_44px_rgba(0,0,0,0.9)]">
      <div className="h-[3px] w-full shrink-0 bg-[#d4b06a]" />

      {/* Header */}
      <div
        onMouseDown={startOverlayDrag}
        data-tauri-drag-region
        className="poe-header-glow select-none cursor-grab active:cursor-grabbing flex items-start justify-between gap-2 border-b border-[#27242a] px-3.5 py-2.5"
      >
        <div className="min-w-0">
          <div className="truncate text-[15px] font-bold text-[#f0d084]">
            {report.node_name}
          </div>
          <div className="mt-0.5 text-xs text-[#9c958a]">
            {report.is_keystone ? "Keystone" : report.is_notable ? "Notable" : "Passive"} ·{" "}
            {report.points_cost} pt
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <button
            onClick={handleCopyPassive}
            title="Copy"
            className="rounded p-1 text-[#756f66] transition hover:bg-[#232128] hover:text-[#ece7dc]"
          >
            {copied ? <Check className="h-3.5 w-3.5 text-[#63d491]" /> : <Copy className="h-3.5 w-3.5" />}
          </button>
          <button
            onClick={onTogglePin}
            title={t.pin}
            className={`rounded p-1 transition ${
              pinned
                ? "bg-[#d4b06a]/15 text-[#e9c983]"
                : "text-[#756f66] hover:bg-[#232128] hover:text-[#ece7dc]"
            }`}
          >
            <Pin className="h-3.5 w-3.5" />
          </button>
          <button
            onClick={onClose}
            title={t.close}
            className="rounded p-1 text-[#756f66] hover:bg-[#232128] hover:text-[#ece7dc]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
      </div>

      {/* Deterministic Math Strip */}
      <div
        className={`flex items-center justify-between gap-3 border-b border-[#242128] px-3.5 py-2.5 ${rec.strip}`}
      >
        <span className={`text-[14px] font-extrabold tracking-wide ${rec.text}`}>
          {rec.label}
        </span>
        <div className="flex items-center gap-3 text-right">
          <div>
            <div className="text-sm font-bold text-[#f0d084]">
              {report.dps_delta_pct >= 0 ? "+" : ""}
              {report.dps_delta_pct.toFixed(1)}% DPS
            </div>
            <div className="text-[11px] text-[#9c958a]">
              {report.dps_per_point >= 0 ? "+" : ""}
              {report.dps_per_point.toFixed(1)}% / pt
            </div>
          </div>
          <div className="border-l border-[#2c2832] pl-3">
            <div className="text-sm font-bold text-[#78e0a1]">
              {report.ehp_delta_pct >= 0 ? "+" : ""}
              {report.ehp_delta_pct.toFixed(1)}% EHP
            </div>
            <div className="text-[11px] text-[#9c958a]">
              {report.spirit_delta > 0 ? `+${report.spirit_delta} Spirit` : report.engine_used}
            </div>
          </div>
        </div>
      </div>

      {/* Body */}
      <div className="overflow-y-auto px-3.5 py-2.5 space-y-2.5">
        <p className="text-[12.5px] leading-snug text-[#ece7dc]">{verdict_text}</p>

        {report.stats.length > 0 && (
          <div className="space-y-1 border-t border-[#232026] pt-2 text-xs text-[#9cb8d9]">
            {report.stats.map((s, i) => (
              <div key={i}>• {s}</div>
            ))}
          </div>
        )}

        {report.better_nearby.length > 0 && (
          <div className="rounded-[4px] border border-[#2f3b33] bg-[#121c16] px-2.5 py-2 space-y-1">
            <div className="text-[10px] font-bold uppercase tracking-wider text-[#6ce09b]">
              {t.passiveNearby}
            </div>
            {report.better_nearby.map((n, i) => (
              <div key={i} className="flex items-center justify-between text-xs text-[#d4cec3]">
                <span>
                  {n.name} ({n.steps} pt)
                </span>
                <span className="font-mono font-bold text-[#78e0a1]">
                  +{n.dps_delta_pct.toFixed(1)}% DPS
                </span>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Footer */}
      <div className="flex items-center justify-between border-t border-[#232026] bg-[#0c0c10] px-3.5 py-1.5 text-[11px] text-[#7a746a]">
        <span>
          {report.engine_used} · {ocr_engine} · {from_ai ? "AI" : t.badgeFree}
        </span>
        <span>{latency_ms}ms · Esc</span>
      </div>
      <AutoHideBar
        running={timerRunning}
        visible={timerVisible}
        durationMs={timerDurationMs}
        resetKey={timerResetKey}
        colorClass="bg-[#d4b06a]"
      />
    </div>
  );
}

const SESSION_CACHE_TTL_MS = 15 * 60 * 1000;
const SESSION_CACHE_MAX = 25;
const aiSessionCache = new Map<string, { res: AskAiResult; ts: number }>();
interface CachedTradeEntry {
  est: TradeEstimate;
  mods: string[];
}
const tradeSessionCache = new Map<string, { res: CachedTradeEntry; ts: number }>();

function getSessionCache<T>(map: Map<string, { res: T; ts: number }>, key: string): T | null {
  const hit = map.get(key);
  if (!hit) return null;
  if (Date.now() - hit.ts > SESSION_CACHE_TTL_MS) {
    map.delete(key);
    return null;
  }
  return hit.res;
}

function setSessionCache<T>(map: Map<string, { res: T; ts: number }>, key: string, res: T) {
  map.delete(key);
  map.set(key, { res, ts: Date.now() });
  if (map.size > SESSION_CACHE_MAX) {
    const oldest = map.keys().next().value;
    if (oldest !== undefined) map.delete(oldest);
  }
}

function ResultCard({
  result,
  minThreshold,
  pinned,
  onTogglePin,
  onClose,
  onTradeBusyChange,
  timerRunning,
  timerVisible,
  timerDurationMs,
  timerResetKey,
  t,
}: {
  result: CheckResult;
  minThreshold: number;
  pinned: boolean;
  onTogglePin: () => void;
  onClose: () => void;
  onTradeBusyChange: (busy: boolean) => void;
  timerRunning: boolean;
  timerVisible: boolean;
  timerDurationMs: number;
  timerResetKey: number;
  t: (typeof translations)[Lang];
}) {
  const {
    item,
    market_price,
    divine_to_exalted,
    chaos_to_exalted,
    verdict,
    build_fit,
    craft_plan,
    craft_diff,
    craft_steps,
    possible_uniques,
    trade_status: initialTradeStatus,
    poe2db_url,
    latency_ms,
  } = result;
  const isTablet = /tablet|скрижал|плитк/i.test(item.item_class) || /tablet|скрижал|плитк/i.test(item.base_type);
  const rarity = RARITY_STYLE[item.rarity];
  const actionLabel: Record<VerdictAction, string> = {
    trash: t.verdictTrash,
    sell: t.verdictSell,
    craft: t.verdictCraft,
    keep: t.verdictKeep,
  };

  // Select up to 4 Top/Good mods by default for Trade filtering; fall back to 3 positive mods.
  const itemModSet = new Set(item.mods.map((m) => m.text));
  const fmtNum = (n: number) =>
    Number.isInteger(n) ? `${n}` : `${Number(n.toFixed(1))}`;
  const formatSyntheticLabel = (label: string, ru: boolean) => {
    if (!ru) return label.replace(/^Weapon\s+/, "").replace(/\btDPS\b/, "DPS");
    return label
      .replace(/^Evasion\b/, "Уклонение")
      .replace(/^Armour\b/, "Броня")
      .replace(/^ES\b/, "ЭЩ")
      .replace(/\bAR\b/g, "Броня")
      .replace(/\bEV\b/g, "Укл")
      .replace(/\bES\b/g, "ЭЩ")
      .replace(/^Spirit\b/, "Дух")
      .replace(/^Weapon\s+/, "")
      .replace(/\btDPS\b/, "DPS")
      .replace(/\bphys\b/, "физ")
      .replace(/\belem\b/, "стих");
  };
  const baseStatChips = verdict.score_breakdown.filter(
    (f) => !itemModSet.has(f.label) && f.quality !== "penalty" && !/^Base ilvl/i.test(f.label)
  );
  const modListFactors = [
    ...verdict.score_breakdown.filter((f) => itemModSet.has(f.label)),
    ...verdict.score_breakdown.filter((f) => !itemModSet.has(f.label) && f.quality === "penalty"),
  ];
  const isIncludedInWeaponDps = (label: string, points: number, quality: RollQuality) =>
    item.weapon_stats !== null && points === 0 && quality === "mid" && itemModSet.has(label);
  const isLocalWeaponFilterMod = (label: string) =>
    item.weapon_stats !== null &&
    /critical hit chance|шанса критического|attack speed|скорости атаки|^adds |^добавляет |increased physical damage|увеличение физического урона/i.test(
      label
    );
  const isArmourItem =
    item.defences.armour !== null ||
    item.defences.evasion !== null ||
    item.defences.energy_shield !== null;
  const isLocalArmourDefenceMod = (label: string) =>
    isArmourItem &&
    (/(?:increased|увеличение|повышение).*(?:armour|evasion|energy shield|брон|уклонен|энергетического щита)/i.test(
      label
    ) ||
      /\+\d+\s+(?:to armour|to evasion|to maximum energy shield|к броне|к уклонению|к максимуму энергетического щита)/i.test(
        label
      ));

  const isUniqueJewel =
    item.rarity === "unique" && /jewel|самоцвет/i.test(item.item_class);
  const isStaticUniqueJewelMod = (text: string): boolean => {
    const t = text.trim();
    if (
      /^passives in radius can be allocated\b/i.test(t) ||
      /^пассивные умения в радиусе могут быть выбраны\b/i.test(t) ||
      /small passive skills in radius grant nothing|малые пассивные умения в радиусе ничего не дают/i.test(t)
    ) {
      return true;
    }
    if (
      /\b\d{3,5}\b/.test(t) &&
      /conquered|заво[её]ван|remembranc|увековеч|воспоминан|in the name of|во имя/i.test(t)
    ) {
      return true;
    }
    return false;
  };
  const isVariableUniqueJewelMod = (text: string): boolean => {
    const t = text.trim();
    return (
      /to level of all .+ skills|к уровню всех умений\s+/i.test(t) ||
      /(?:small|notable) passive skills in radius also grant|(?:малые|значимые) пассивные умения в радиусе также/i.test(
        t
      ) ||
      /only affects passives in .+ ring|влияет только на пассивные умения внутри .+ кольца/i.test(
        t
      ) ||
      /passives in radius of .+ can be allocated|пассивные умения в радиусе .+ могут быть выбраны/i.test(
        t
      ) ||
      /^(?:allocates|активирует)\s+/i.test(t)
    );
  };
  const isUniqueModFilterable = (m: (typeof item.mods)[number]): boolean =>
    m.roll_pct !== null || (isUniqueJewel && m.kind !== "rune" && !isStaticUniqueJewelMod(m.text));

  const initialCachedTrade = getSessionCache(tradeSessionCache, item.raw_text);
  const defaultSelectedMods = useMemo<string[]>(() => {
    if (isUniqueJewel) {
      const explicitMods = item.mods.filter(
        (m) => m.kind === "explicit" && !isStaticUniqueJewelMod(m.text)
      );
      // 1. Variable chase jewel mods (Prism of Belief, Against the Darkness,
      //    Controlled Metamorphosis ring size, From Nothing keystone, Megalomaniac notables)
      const variableMods = explicitMods
        .filter((m) => isVariableUniqueJewelMod(m.text))
        .map((m) => m.text)
        .slice(0, 3);
      if (variableMods.length > 0) return variableMods;

      // 2. Heart of the Well: 4 random explicit mods define the entire price
      const canonical = (item.canonical_lookup_name ?? item.name).toLowerCase();
      if (canonical === "heart of the well" || /сердце колодца/i.test(item.name)) {
        const prio = (txt: string) =>
          /extra .*damage|дополнительн.*урон|crit|крит|speed|скорост|maximum life|максимуму здоровья|energy shield|энергетического щита/i.test(
            txt
          )
            ? 0
            : 1;
        return [...explicitMods]
          .filter((m) => !m.text.trim().startsWith("-"))
          .sort((a, b) => prio(a.text) - prio(b.text))
          .slice(0, 3)
          .map((m) => m.text);
      }

      // 3. Roll-driven unique jewels (e.g. The Adorned or high-roll jewels >= 80%)
      const isAdorned = canonical === "the adorned" || /украшенный/i.test(item.name);
      const minRoll = isAdorned ? 50 : 80;
      return explicitMods
        .filter(
          (m) =>
            m.roll_pct !== null &&
            !m.text.trim().startsWith("-") &&
            (m.is_overroll || m.roll_pct >= minRoll)
        )
        .slice(0, 2)
        .map((m) => m.text);
    }

    const filterable = verdict.score_breakdown.filter(
      (f) =>
        f.points > 0 &&
        f.affix_kind !== "implicit" &&
        itemModSet.has(f.label) &&
        !isLocalWeaponFilterMod(f.label) &&
        !isLocalArmourDefenceMod(f.label)
    );
    const isBoots = /boot|сапог|ботин/i.test(item.item_class);
    const isBodyOrAmulet = /body|доспех|amulet|амулет/i.test(item.item_class);
    const isCasterItem = /wand|жезл|staff|stave|посох|focus|foci|фокус/i.test(item.item_class);
    const strong = filterable.filter(
      (f) =>
        f.quality === "top" ||
        f.quality === "good" ||
        (isBoots && /movement speed|скорости передвижения/i.test(f.label)) ||
        (isBodyOrAmulet &&
          /to spirit|к духу/i.test(f.label) &&
          (parseSingleNumberStat(f.label)?.value ?? 0) >= 30)
    );
    const hasDpsFilter = Boolean(item.weapon_stats && item.weapon_stats.total_dps >= 150);
    // On high-DPS weapons, Equipment DPS >= 85% already anchors the search; only auto-check truly
    // strong extra mods (+Skills, Crit, Arrows) instead of falling back to Mid utility like Life on Kill.
    const rawPool = hasDpsFilter || strong.length >= 2 ? strong : filterable;
    // Slot-aware priority for top 3 auto-selected Trade filters:
    // - Caster gear: prefer Cast Speed over single Attributes (+Int).
    // - Amulets / Body Armour: ALWAYS prioritize +Level to Skills and +Spirit (>= 30) first,
    //   since Spirit on an Amulet with +Skills is a 10x+ price multiplier.
    const poolSorted = isCasterItem
      ? [...rawPool].sort((a, b) => {
          const prio = (lbl: string) =>
            /cast speed|скорости сотворения/i.test(lbl)
              ? -1
              : /to (intelligence|strength|dexterity)|к (интеллекту|силе|ловкости)/i.test(lbl)
                ? 1
                : 0;
          return prio(a.label) - prio(b.label);
        })
      : isBodyOrAmulet
        ? [...rawPool].sort((a, b) => {
            const prio = (lbl: string) =>
              /to level of all|к уровню всех|к уровню умений/i.test(lbl)
                ? -2
                : /to spirit|к духу/i.test(lbl) &&
                    (parseSingleNumberStat(lbl)?.value ?? 0) >= 30
                  ? -1
                  : 0;
            return prio(a.label) - prio(b.label);
          })
        : rawPool;
    // Prefer non-hybrid mod labels over hybrid labels for the same stat template so `defaultSelectedMods`
    // matches `mergeDuplicateModFactors`'s `tradeKey` and keeps `isCustomSelection` accurate after toggles.
    const pool = [...poolSorted].sort((a, b) => {
      const sa = parseSingleNumberStat(a.label);
      const sb = parseSingleNumberStat(b.label);
      if (sa && sb && sa.template === sb.template) {
        return Number(Boolean(a.is_hybrid)) - Number(Boolean(b.is_hybrid));
      }
      return 0;
    });
    // Count all Elemental Resistances as ONE Trade filter slot (they merge into pseudo_total_elemental_resistance),
    // so triple-res gear auto-selects Life + all 3 resists on the first click!
    const chosen: string[] = [];
    const seenTemplates = new Set<string>();
    let slotsUsed = 0;
    let eleResSlotUsed = false;
    let singleElePctDmgUsed = false;
    const isRingOrAmulet = /ring|кольц|amulet|амулет/i.test(item.item_class);
    const isSingleElementPctDmg = (lbl: string): boolean =>
      /(?:increased|увеличение).*(?:fire|cold|lightning|огн|холод|молн).*(?:damage|урон)|(?:увеличение урона от (?:огня|холода|молнии))/i.test(
        lbl
      ) && !/elemental|стихий|adds |добавляет |resistance|сопротивлен/i.test(lbl);
    for (const f of pool) {
      const single = parseSingleNumberStat(f.label);
      if (single && seenTemplates.has(single.template)) {
        continue;
      }
      if (isRingOrAmulet && isSingleElementPctDmg(f.label)) {
        if (singleElePctDmgUsed) continue;
        singleElePctDmgUsed = true;
      }
      const isEle = isEleResFilterLabel(f.label);
      // Allow a 4th auto-selected Trade filter slot ONLY for genuine Top-tier chase mods
      // (e.g. 4x T1/T2 Rank S rings/amulets with All Res + Life + Chaos Dmg + Chaos Res).
      const slotLimit = f.quality === "top" ? 4 : 3;
      if (isEle) {
        if (!eleResSlotUsed) {
          if (slotsUsed >= slotLimit) continue;
          eleResSlotUsed = true;
          slotsUsed += 1;
        }
      } else {
        if (slotsUsed >= slotLimit) continue;
        slotsUsed += 1;
      }
      if (single) seenTemplates.add(single.template);
      chosen.push(f.label);
    }
    // If Elemental Resistance is already part of the selected filter set, include any remaining
    // Mid+ (>= 15% / points >= 5) elemental resists on the item too: they all merge into the
    // single `pseudo_total_elemental_resistance` filter instead of under-counting total resists.
    if (eleResSlotUsed) {
      for (const f of filterable) {
        if (
          f.points >= 5 &&
          isEleResFilterLabel(f.label) &&
          !chosen.includes(f.label)
        ) {
          chosen.push(f.label);
        }
      }
    }
    if (chosen.length > 0 || hasDpsFilter) return chosen;
    return verdict.key_mods.filter((m) => itemModSet.has(m)).slice(0, 3);
  }, [item.raw_text]);
  const [selectedMods, setSelectedMods] = useState<string[]>(() =>
    initialCachedTrade ? initialCachedTrade.mods : defaultSelectedMods
  );
  const isCustomSelection =
    selectedMods.length !== defaultSelectedMods.length ||
    selectedMods.some((m) => !defaultSelectedMods.includes(m));
  const [lastSearchedMods, setLastSearchedMods] = useState<string[] | null>(
    () => initialCachedTrade?.mods ?? null
  );
  const [tradeStatus, setTradeStatus] = useState<string>(() => {
    const src = initialCachedTrade?.est.status_option ?? initialTradeStatus;
    return src === "available" ? "available" : "securable";
  });
  const [thisBaseOnly, setThisBaseOnly] = useState<boolean>(
    () => Boolean(initialCachedTrade?.est.this_base_only)
  );
  const [diffDismissed, setDiffDismissed] = useState(false);
  const [overlayTab, setOverlayTab] = useState<"overview" | "craft_log">("overview");
  const [tradeLoading, setTradeLoading] = useState(false);
  const [tradeResult, setTradeResult] = useState<TradeEstimate | null>(
    () => initialCachedTrade?.est ?? null
  );
  const [tradeError, setTradeError] = useState<string | null>(null);
  const [tradeCooldown, setTradeCooldown] = useState(0);
  const [aiLoading, setAiLoading] = useState(false);
  const [aiOverride, setAiOverride] = useState<AskAiResult | null>(() =>
    getSessionCache(aiSessionCache, item.raw_text)
  );
  const [aiError, setAiError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [flagged, setFlagged] = useState(false);

  const activeVerdict = aiOverride?.verdict ?? verdict;
  const displayLatency = aiOverride?.latency_ms ?? latency_ms;

  useEffect(() => {
    void api.getTradeCooldownSecs().then(setTradeCooldown).catch(() => {});
  }, []);

  useEffect(() => {
    if (tradeCooldown <= 0) return;
    const id = window.setInterval(() => {
      setTradeCooldown((s) => (s > 1 ? s - 1 : 0));
    }, 1000);
    return () => window.clearInterval(id);
  }, [tradeCooldown > 0]);

  const approxDivRate =
    divine_to_exalted && divine_to_exalted > 0
      ? divine_to_exalted
      : market_price && market_price.divine_value > 0.0001
        ? market_price.exalted_value / market_price.divine_value
        : null;

  const fmtExNum = (v: number) =>
    v >= 10
      ? `${Math.round(v)}`
      : v < 1
        ? v.toFixed(2)
        : Number.isInteger(Math.round(v * 10) / 10)
          ? `${Math.round(v)}`
          : v.toFixed(1);

  const approxChaosRate =
    chaos_to_exalted && chaos_to_exalted > 1 ? chaos_to_exalted : null;

  // Smart Chaos display (Variant A): when Trade listings are predominantly priced in Chaos (>=50%)
  // and the median sits between 1.5 chaos and 1 divine, display in Chaos (with ~ex equivalent below).
  const preferChaosDisplay = Boolean(
    approxChaosRate &&
      tradeResult &&
      tradeResult.listings.length > 0 &&
      tradeResult.median_exalted >= approxChaosRate * 1.5 &&
      (!approxDivRate || tradeResult.median_exalted < approxDivRate) &&
      tradeResult.listings.filter((l) => l.price_currency.toLowerCase() === "chaos").length * 2 >=
        tradeResult.listings.length
  );

  const fmtAdaptivePrice = (ex: number) => {
    if (approxDivRate && approxDivRate > 1 && ex >= approxDivRate) {
      const d = ex / approxDivRate;
      return `~${d >= 10 ? d.toFixed(1) : d.toFixed(2)} div`;
    }
    return `~${fmtExNum(ex)} ex`;
  };

  const fmtTradePrice = (ex: number) => {
    if (approxDivRate && approxDivRate > 1 && ex >= approxDivRate) {
      const d = ex / approxDivRate;
      return `~${d >= 10 ? d.toFixed(1) : d.toFixed(2)} div`;
    }
    if (preferChaosDisplay && approxChaosRate && ex >= approxChaosRate) {
      const c = ex / approxChaosRate;
      return `~${fmtExNum(c)} chaos`;
    }
    return `~${fmtExNum(ex)} ex`;
  };

  const fmtSourceLabel = (src: string, ru: boolean) => {
    const m = /^([^(]+?)\s*\((\d+)\s+lots?\)$/i.exec(src.trim());
    if (m) {
      const name = m[1].trim();
      const count = m[2];
      return `${name} · ${count} ${ru ? "лотов" : "listings"}`;
    }
    return src;
  };

  // Guard against false promotion when an over-filtered search has <=20 listings with an extreme
  // outlier spread (e.g. 1 ex -> 20 div), OR <=5 listings while filtering on Weak (0-pt) filler mods.
  const searchedModsList = lastSearchedMods ?? selectedMods;
  const searchedWeakMod = searchedModsList.some((m) =>
    verdict.score_breakdown.some(
      (f) => f.label === m && f.points <= 0 && f.quality === "weak"
    )
  );
  const unreliableOverfiltered = Boolean(
    tradeResult &&
      ((tradeResult.total_matches <= 20 &&
        tradeResult.min_exalted > 0 &&
        tradeResult.min_exalted <= minThreshold &&
        tradeResult.max_exalted > tradeResult.min_exalted * 4.0) ||
        (searchedWeakMod &&
          tradeResult.total_matches <= 5 &&
          (verdict.local_score ?? 100) < 60))
  );

  // Sync verdict, rank emblem, and header price BOTH up and down when live Trade results arrive.
  const promotedToSell = Boolean(
    !item.unidentified &&
      !unreliableOverfiltered &&
      tradeResult &&
      tradeResult.sample_count >= 1 &&
      tradeResult.median_exalted >= minThreshold
  );
  const demotedByCheapTrade = Boolean(
    !item.unidentified &&
      !promotedToSell &&
      activeVerdict.action !== "craft" &&
      tradeResult &&
      tradeResult.sample_count >= 3 &&
      tradeResult.total_matches >= 20 &&
      tradeResult.median_exalted > 0 &&
      tradeResult.median_exalted < minThreshold
  );
  const isUiRu = t.verdictTrash === "МУСОР";
  const effectiveAction = promotedToSell
    ? "sell"
    : demotedByCheapTrade
      ? "trash"
      : activeVerdict.action;
  const gradeRank: Record<string, number> = { D: 0, C: 1, B: 2, A: 3, S: 4 };
  const tradeImpliedGrade =
    tradeResult &&
    !unreliableOverfiltered &&
    tradeResult.sample_count >= 3 &&
    tradeResult.total_matches >= 5
      ? approxDivRate && tradeResult.median_exalted >= approxDivRate
        ? "S"
        : tradeResult.median_exalted >= Math.max(20, minThreshold * 4)
          ? "A"
          : tradeResult.median_exalted >= minThreshold
            ? "B"
            : tradeResult.total_matches >= 20
              ? tradeResult.median_exalted <= 1.2
                ? "D"
                : "C"
              : null
      : null;
  const baseGrade = activeVerdict.score_grade ?? verdict.score_grade;
  const highConfidenceTrade = Boolean(
    tradeResult && !unreliableOverfiltered && tradeResult.sample_count >= 5 && tradeResult.total_matches >= 20
  );
  const effectiveGrade =
    tradeImpliedGrade &&
    (!baseGrade ||
      item.rarity === "unique" ||
      demotedByCheapTrade ||
      highConfidenceTrade ||
      (gradeRank[tradeImpliedGrade] ?? 0) > (gradeRank[baseGrade] ?? 0))
      ? tradeImpliedGrade
      : baseGrade;
  const gradeOverriddenByTrade = Boolean(
    tradeImpliedGrade && baseGrade && effectiveGrade && effectiveGrade !== baseGrade
  );
  const liveTradeSummary =
    !activeVerdict.from_ai && tradeResult && (promotedToSell || demotedByCheapTrade)
      ? promotedToSell
        ? isUiRu
          ? `Живой Trade подтверждает ${fmtTradePrice(tradeResult.median_exalted)} (${tradeResult.total_matches} лотов): не ниже порога продажи (${minThreshold} ex).`
          : `Live Trade confirms ${fmtTradePrice(tradeResult.median_exalted)} (${tradeResult.total_matches} ${tradeResult.total_matches === 1 ? "listing" : "listings"}), meets your ${minThreshold} ex sell threshold.`
        : isUiRu
          ? `Живой Trade показывает ${fmtTradePrice(tradeResult.median_exalted)} (${tradeResult.total_matches} лотов): ниже порога продажи (${minThreshold} ex).`
          : `Live Trade shows ${fmtTradePrice(tradeResult.median_exalted)} (${tradeResult.total_matches} listings), below your ${minThreshold} ex sell threshold.`
      : null;
  const displayedSummary = liveTradeSummary ?? activeVerdict.summary;
  const effectiveLabel = promotedToSell
    ? tradeImpliedGrade === "S" && item.rarity === "unique"
      ? isUiRu
        ? "ДЖЕКПОТ"
        : "CHASE"
      : t.verdictSell
    : demotedByCheapTrade
      ? isUiRu
        ? "ДЕШЁВОЕ"
        : "CHEAP"
      : item.unidentified
        ? t.verdictIdentify
        : activeVerdict.action_label || actionLabel[effectiveAction];
  const effStyle = VERDICT_STYLE[effectiveAction] ?? VERDICT_STYLE.keep;

  const hasOverroll = item.mods.some((m) => m.is_overroll);
  const hasKnownPrice = Boolean(
    market_price || (tradeResult && tradeResult.sample_count > 0)
  );
  const canAskAi =
    !item.unidentified &&
    !activeVerdict.from_ai &&
    !["quest", "normal", "currency", "gem"].includes(item.rarity) &&
    !(item.rarity === "unique" && hasKnownPrice && !hasOverroll);
  const tradeConfirmedTrash = Boolean(
    tradeResult &&
      tradeResult.sample_count >= 3 &&
      tradeResult.median_exalted < minThreshold
  );
  const isWaystone =
    /waystone|путев/i.test(item.item_class) || /waystone|путев/i.test(item.base_type);
  const suggestAi =
    canAskAi &&
    !isWaystone &&
    !tradeConfirmedTrash &&
    (((item.rarity === "rare" || item.rarity === "magic") &&
      activeVerdict.local_score !== null &&
      activeVerdict.local_score >= 38 &&
      activeVerdict.local_score <= 74 &&
      (item.item_level ?? 75) >= 65) ||
      item.mods.some((m) => m.kind === "fractured" || m.kind === "desecrated") ||
      (/jewel|самоцвет/i.test(item.item_class) && (activeVerdict.local_score ?? 0) >= 35));

  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const handleAskAi = async () => {
    if (aiLoading) return;
    setAiLoading(true);
    onTradeBusyChange(true);
    setAiError(null);
    try {
      const res = await api.askAiForItem(
        item,
        market_price,
        divine_to_exalted,
        tradeResult
      );
      setSessionCache(aiSessionCache, item.raw_text, res);
      if (mountedRef.current) setAiOverride(res);
    } catch (e) {
      if (mountedRef.current) setAiError(String(e));
    } finally {
      if (mountedRef.current) {
        setAiLoading(false);
        onTradeBusyChange(false);
      }
    }
  };

  const handleFlag = () => {
    if (flagged) return;
    setFlagged(true);
    const priceParts: string[] = [];
    if (tradeResult) {
      if (tradeResult.sample_count > 0) {
        priceParts.push(
          `Trade: ${tradeResult.min_exalted.toFixed(1)}-${tradeResult.max_exalted.toFixed(1)} ex (med ${tradeResult.median_exalted.toFixed(1)} ex, ${tradeResult.total_matches} lots)`
        );
      } else {
        priceParts.push(`Trade: 0 lots (${tradeResult.matched_mods.length} mods)`);
      }
    }
    if (market_price) {
      priceParts.push(
        `Market: ${market_price.exalted_value.toFixed(1)} ex (${market_price.source})`
      );
    }
    const breakdownStr =
      verdict.score_breakdown.length > 0
        ? verdict.score_breakdown
            .slice(0, 6)
            .map((f) => `${f.label} (${f.points > 0 ? `+${f.points}` : f.points})`)
            .join(" | ")
        : null;
    void api.flagEvalItem({
      item_name: item.name,
      base_type: item.base_type,
      item_class: item.item_class,
      rarity: item.rarity,
      locale: item.locale,
      verdict_action: effectiveAction,
      score: activeVerdict.local_score,
      summary: displayedSummary,
      engine: activeVerdict.from_ai ? `AI: ${activeVerdict.model_used}` : "Local",
      price_info: priceParts.length > 0 ? priceParts.join(" · ") : null,
      trade_url: tradeResult?.trade_url ?? null,
      breakdown: breakdownStr,
      raw_clipboard: item.raw_text,
    });
  };

  const handleCopyCard = () => {
    const lines: string[] = [item.name];
    if (item.base_type !== item.name) lines.push(item.base_type);
    const liveTradeSuffix =
      tradeResult && tradeResult.sample_count > 0
        ? ` | Trade ${fmtTradePrice(tradeResult.median_exalted)}`
        : market_price
          ? ` | ${market_price.exalted_value.toFixed(1)} ex`
          : "";
    if (effectiveGrade && verdict.local_score !== null) {
      lines.push(
        gradeOverriddenByTrade
          ? `${effectiveLabel} | Rank ${effectiveGrade} (${isUiRu ? "статы" : "mods"} ${verdict.local_score}/100)${liveTradeSuffix}`
          : `${effectiveLabel} | Rank ${effectiveGrade} (${verdict.local_score}/100)${liveTradeSuffix}`
      );
    } else if (liveTradeSuffix) {
      lines.push(`${effectiveLabel}${liveTradeSuffix}`);
    } else {
      lines.push(effectiveLabel);
    }
    lines.push(
      activeVerdict.from_ai
        ? `${isUiRu ? "AI вердикт" : "AI verdict"}: ${activeVerdict.summary}`
        : displayedSummary
    );
    if (activeVerdict.score_breakdown.length > 0) {
      for (const f of activeVerdict.score_breakdown) {
        const pts = f.points > 0 ? `+${f.points}` : `${f.points}`;
        lines.push(`• ${f.label} (${pts})`);
      }
    } else if (item.rarity === "unique" && item.mods.length > 0) {
      for (const m of item.mods.filter((mod) => mod.kind !== "rune")) {
        const tag = m.is_overroll
          ? " [MAX+]"
          : m.roll_pct !== null
            ? ` (${m.roll_pct}%)`
            : "";
        lines.push(`• ${m.text}${tag}`);
      }
    }
    if (activeVerdict.from_ai && activeVerdict.craft_advice) {
      for (const line of activeVerdict.craft_advice.split("\n")) {
        lines.push(line.replace(/^[A-Z]\|/, "• "));
      }
    }
    void navigator.clipboard.writeText(lines.join("\n"));
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1400);
  };

  const tradeFiltersDirty = Boolean(
    tradeResult &&
      lastSearchedMods &&
      ([...selectedMods].sort().join("||") !== [...lastSearchedMods].sort().join("||"))
  );

  const toggleMod = (modText: string, groupKeys?: string[]) => {
    const keys = groupKeys && groupKeys.length > 0 ? groupKeys : [modText];
    setSelectedMods((prev) => {
      const anyChecked = keys.some((k) => prev.includes(k));
      if (anyChecked) {
        return prev.filter((m) => !keys.includes(m));
      }
      return [...prev, modText];
    });
  };

  const handleTradeSearch = async (
    modsOverride?: string[],
    statusOverride?: string,
    baseOnlyOverride?: boolean
  ) => {
    if (tradeCooldown > 0) return;
    const modsToUse = modsOverride ?? selectedMods;
    const statusToUse = statusOverride ?? tradeStatus;
    const baseOnlyToUse = baseOnlyOverride ?? thisBaseOnly;
    setTradeLoading(true);
    onTradeBusyChange(true);
    setTradeError(null);
    try {
      const est = await api.searchTradeSimilar(item, modsToUse, statusToUse, baseOnlyToUse);
      setSessionCache(tradeSessionCache, item.raw_text, { est, mods: [...modsToUse] });
      if (mountedRef.current) {
        setLastSearchedMods([...modsToUse]);
        setTradeResult(est);
      }
    } catch (e) {
      if (mountedRef.current) {
        setTradeError(String(e));
        void api.getTradeCooldownSecs().then((s) => {
          if (mountedRef.current) setTradeCooldown(s);
        }).catch(() => {});
      }
    } finally {
      if (mountedRef.current) {
        setTradeLoading(false);
        onTradeBusyChange(false);
      }
    }
  };

  const handleToggleTradeStatus = (nextStatus: "securable" | "available") => {
    if (nextStatus === tradeStatus || tradeLoading) return;
    setTradeStatus(nextStatus);
    void handleTradeSearch(undefined, nextStatus, undefined);
  };

  const handleToggleBaseOnly = () => {
    if (tradeLoading) return;
    const next = !thisBaseOnly;
    setThisBaseOnly(next);
    void handleTradeSearch(undefined, undefined, next);
  };

  const handleRelaxAndRetry = () => {
    if (selectedMods.length <= 1) return;
    // Drop the last (lowest-scoring) selected mod and immediately re-run Trade API search
    const nextMods = selectedMods.slice(0, selectedMods.length - 1);
    setSelectedMods(nextMods);
    void handleTradeSearch(nextMods);
  };

  return (
    <div className="flex max-h-[calc(100vh-12px)] flex-col overflow-hidden rounded-[5px] border border-[#40382d] bg-[#101014]/96 shadow-[0_16px_44px_rgba(0,0,0,0.9)]">
      {/* Top Rarity Bar */}
      <div className={`h-[3px] w-full shrink-0 ${rarity.topRule}`} />

      {/* Item Header */}
      <div
        onMouseDown={startOverlayDrag}
        data-tauri-drag-region
        className="poe-header-glow select-none cursor-grab active:cursor-grabbing flex items-start justify-between gap-2 border-b border-[#27242a] px-3.5 py-2.5"
      >
        <div className="min-w-0">
          <div className={`truncate text-[15px] font-bold leading-snug ${rarity.title}`}>
            {item.name}
          </div>
          <div className="mt-0.5 flex flex-wrap items-center gap-x-2 text-xs text-[#9c958a]">
            {item.base_type !== item.name && <span className="truncate">{item.base_type}</span>}
            {item.item_level !== null && <span>ilvl {item.item_level}</span>}
            {(item.open_prefixes !== null || item.open_suffixes !== null) && (() => {
              const op = item.open_prefixes ?? 0;
              const os = item.open_suffixes ?? 0;
              const totalOpen = op + os;
              const ru = isUiRu;
              return (
                <span className="group relative inline-flex cursor-help items-center font-medium text-[#e9c983] underline decoration-[#75623d] decoration-dotted underline-offset-2">
                  {op}P / {os}S
                  <span className="pointer-events-none absolute left-0 top-full z-50 mt-1.5 w-max max-w-[245px] rounded-[4px] border border-[#3d3745] bg-[#141319] px-2.5 py-1.5 text-[11px] font-normal leading-snug text-[#d4cec3] no-underline opacity-0 shadow-[0_8px_24px_rgba(0,0,0,0.92)] transition-opacity duration-150 group-hover:opacity-100">
                    <span className="block font-semibold text-[#ece7dc]">
                      {ru
                        ? `Свободно: ${op} преф., ${os} суфф.`
                        : `Open slots: ${op} Prefix, ${os} Suffix`}
                    </span>
                    <span className="mt-0.5 block text-[#9c958a]">
                      {totalOpen === 0
                        ? ru
                          ? "Все слоты модов заняты (Экзальт не влезет)."
                          : "All affix slots are full (no room for Exalts)."
                        : ru
                          ? `Можно докинуть ещё ${totalOpen} мод(а) Сферой возвышения.`
                          : `Room to add ${totalOpen} more mod(s) with Exalted Orbs.`}
                    </span>
                  </span>
                </span>
              );
            })()}
            {baseStatChips.map((chip, i) => (
              <span
                key={i}
                className="rounded border border-[#2f2c36] bg-[#1d1c22] px-1.5 py-[1px] text-[11px] font-medium text-[#cfc9be]"
              >
                {formatSyntheticLabel(chip.label, isUiRu)}
              </span>
            ))}
            {isWaystone &&
              verdict.highlights.map((hl, i) => {
                const chip = formatWaystoneChip(hl, isUiRu);
                return (
                  <span
                    key={`ws-${i}`}
                    title={chip.tip || undefined}
                    className={`rounded border border-[#2f2c36] bg-[#1d1c22] px-1.5 py-[1px] text-[11px] font-medium text-[#cfc9be] ${
                      chip.tip ? "cursor-help" : ""
                    }`}
                  >
                    {chip.label}
                  </span>
                );
              })}
            {isTablet &&
              verdict.highlights
                .filter((hl) => /^Uses\s+\d+$/i.test(hl))
                .map((hl, i) => {
                  const n = hl.replace(/^Uses\s+/i, "");
                  return (
                    <span
                      key={`tab-${i}`}
                      className="rounded border border-[#2f2c36] bg-[#1d1c22] px-1.5 py-[1px] text-[11px] font-medium text-[#cfc9be]"
                    >
                      {isUiRu ? `${n} исп.` : `${n} uses`}
                    </span>
                  );
                })}
            {item.rarity === "unique" && item.avg_roll_pct !== null && (
              <span
                title={
                  isUiRu
                    ? "Среднее качество роллов уника внутри его диапазонов (min–max)"
                    : "Average roll perfection within this unique's (min–max) ranges"
                }
                className={`cursor-help font-medium ${
                  item.avg_roll_pct >= 85
                    ? "text-[#78e0a1]"
                    : item.avg_roll_pct <= 30
                      ? "text-[#a7a095]"
                      : "text-[#e9c983]"
                }`}
              >
                {isUiRu ? `Ролл ${item.avg_roll_pct}%` : `Roll ${item.avg_roll_pct}%`}
              </span>
            )}
            {item.has_overroll && (
              <span
                title={
                  isUiRu
                    ? "Значение выше обычного максимума (после сферы Ваал)"
                    : "Rolled above normal maximum via Vaal Orb corruption"
                }
                className="cursor-help rounded bg-[#2b2213] border border-[#b58d3e] px-1 text-[10px] font-bold text-[#f0d084]"
              >
                {isUiRu ? "Сверх макс." : "Overroll"}
              </span>
            )}
            {item.corrupted && <span className="font-medium text-[#f06e6e]">{t.corrupted}</span>}
            {item.unidentified && (
              <span className="font-medium text-[#ebca7a]">{t.unidentified}</span>
            )}
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <HeaderIconTip tip={t.flagTooltip}>
            <button
              onClick={handleFlag}
              aria-label={t.flagTooltip}
              className={`flex items-center gap-1 rounded px-1.5 py-1 transition ${
                flagged
                  ? "bg-[#1f3628] text-[#78e0a1]"
                  : "text-[#756f66] hover:bg-[#232128] hover:text-[#ece7dc]"
              }`}
            >
              {flagged ? (
                <>
                  <Check className="h-3.5 w-3.5" />
                  <span className="text-[11px] font-medium leading-none">{t.flagSent}</span>
                </>
              ) : (
                <Flag className="h-3.5 w-3.5" />
              )}
            </button>
          </HeaderIconTip>
          <HeaderIconTip tip={isUiRu ? "Копировать карточку" : "Copy summary"}>
            <button
              onClick={handleCopyCard}
              aria-label="Copy"
              className="rounded p-1 text-[#756f66] transition hover:bg-[#232128] hover:text-[#ece7dc]"
            >
              {copied ? <Check className="h-3.5 w-3.5 text-[#63d491]" /> : <Copy className="h-3.5 w-3.5" />}
            </button>
          </HeaderIconTip>
          <HeaderIconTip tip={t.pin}>
            <button
              onClick={onTogglePin}
              aria-label={t.pin}
              className={`rounded p-1 transition ${
                pinned
                  ? "bg-[#d4b06a]/15 text-[#e9c983]"
                  : "text-[#756f66] hover:bg-[#232128] hover:text-[#ece7dc]"
              }`}
            >
              <Pin className="h-3.5 w-3.5" />
            </button>
          </HeaderIconTip>
          <HeaderIconTip tip={t.close}>
            <button
              onClick={onClose}
              aria-label={t.close}
              className="rounded p-1 text-[#756f66] hover:bg-[#232128] hover:text-[#ece7dc]"
            >
              <X className="h-4 w-4" />
            </button>
          </HeaderIconTip>
        </div>
      </div>

      {/* Verdict & Price */}
      <div
        className={`flex items-center justify-between gap-3 border-b border-[#242128] px-3.5 py-2.5 ${effStyle.stripBg}`}
      >
        <div className="flex items-center gap-3">
          {effectiveGrade && <RankEmblem grade={effectiveGrade} ru={isUiRu} />}
          <div>
            <div className={`text-[14px] font-extrabold tracking-wide ${effStyle.text}`}>
              {effectiveLabel}
            </div>
            {verdict.local_score !== null && (
              <div className="group relative mt-1 flex cursor-help items-center gap-2">
                {gradeOverriddenByTrade ? (
                  <span className="text-[11.5px] text-[#9c958a] underline decoration-[#5a544c] decoration-dotted underline-offset-2">
                    {isUiRu ? "Статы" : "Mod score"}{" "}
                    <span className="font-semibold text-[#d4cec3]">{verdict.local_score}</span>/100
                    {" · "}
                    {isUiRu ? "ранг по рынку" : "rank by Trade"}
                  </span>
                ) : (
                  <>
                    <div className="h-1.5 w-24 overflow-hidden rounded-full bg-[#242229]">
                      <div
                        className={`h-full rounded-full ${effStyle.bar}`}
                        style={{ width: `${verdict.local_score}%` }}
                      />
                    </div>
                    <span className="text-xs font-bold text-[#ece7dc] underline decoration-[#5a544c] decoration-dotted underline-offset-2">
                      {verdict.local_score}
                      <span className="font-normal text-[#857e73]">/100</span>
                    </span>
                  </>
                )}
                {verdict.score_breakdown.length > 0 && (
                  <div className="pointer-events-none absolute left-0 top-full z-50 mt-2 w-[310px] rounded-[4px] border border-[#3d3745] bg-[#141319] p-2.5 text-[11px] leading-snug text-[#d4cec3] opacity-0 shadow-[0_12px_32px_rgba(0,0,0,0.95)] transition-opacity duration-150 group-hover:opacity-100">
                    <div className="mb-1.5 flex items-center justify-between border-b border-[#272430] pb-1 text-[10px] font-semibold uppercase tracking-wider text-[#9c958a]">
                      <span>{isUiRu ? "Расчёт оценки" : "Score breakdown"}</span>
                      <span className="font-mono text-[#ece7dc]">{verdict.local_score}/100</span>
                    </div>
                    <div className="space-y-1">
                      {verdict.score_breakdown.slice(0, 8).map((f, i) => {
                        const rowSt = ROLL_ROW[f.quality];
                        const rowInDps = isIncludedInWeaponDps(f.label, f.points, f.quality);
                        const pStr = rowInDps
                          ? isUiRu
                            ? "в DPS"
                            : "in DPS"
                          : f.points > 0
                            ? `+${f.points}`
                            : `${f.points}`;
                        return (
                          <div key={i} className="flex items-center justify-between gap-2">
                            <span className="truncate text-[#c9c3b8]">
                              {itemModSet.has(f.label)
                                ? f.label
                                : formatSyntheticLabel(f.label, isUiRu)}
                            </span>
                            <span
                              className={`shrink-0 font-mono font-bold ${
                                rowInDps ? "text-[#85a8cc]" : rowSt.pts
                              }`}
                            >
                              {pStr}
                            </span>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>
        </div>

        {tradeResult && tradeResult.sample_count > 0 ? (
          <div className="text-right">
            <div className="text-base font-bold text-[#f0d084]">
              {fmtTradePrice(tradeResult.median_exalted)}
            </div>
            <div className="text-[11px] text-[#948c80]">
              {(approxDivRate && tradeResult.median_exalted >= approxDivRate) ||
              (preferChaosDisplay && approxChaosRate && tradeResult.median_exalted >= approxChaosRate)
                ? `~${Math.round(tradeResult.median_exalted)} ex · `
                : approxDivRate && tradeResult.median_exalted >= approxDivRate * 0.5
                  ? `~${(tradeResult.median_exalted / approxDivRate).toFixed(2)} div · `
                  : ""}
              Trade · {tradeResult.total_matches}{" "}
              {isUiRu
                ? "лотов"
                : tradeResult.total_matches === 1
                  ? "listing"
                  : "listings"}
            </div>
          </div>
        ) : (
          market_price && (
            <div className="text-right">
              <div className="text-base font-bold text-[#f0d084]">
                {market_price.divine_value >= 1
                  ? `~${market_price.divine_value >= 10 ? market_price.divine_value.toFixed(1) : market_price.divine_value.toFixed(2)} div`
                  : `${fmtExNum(market_price.exalted_value)} ex`}
              </div>
              {item.stack_size && item.stack_size[0] > 1 && (
                <div className="text-[11px] font-semibold text-[#78e0a1]">
                  ×{item.stack_size[0]} ={" "}
                  {market_price.divine_value * item.stack_size[0] >= 1
                    ? `${(market_price.divine_value * item.stack_size[0]).toFixed(2)} div`
                    : `${(market_price.exalted_value * item.stack_size[0]).toFixed(1)} ex`}
                </div>
              )}
              <div className="text-[11px] text-[#948c80]">
                {market_price.divine_value >= 1
                  ? `~${Math.round(market_price.exalted_value)} ex · ${fmtSourceLabel(market_price.source, isUiRu)}`
                  : market_price.divine_value >= 0.1
                    ? `${market_price.divine_value.toFixed(2)} div · ${fmtSourceLabel(market_price.source, isUiRu)}`
                    : fmtSourceLabel(market_price.source, isUiRu)}
              </div>
            </div>
          )
        )}
      </div>

      {/* Conditional Overlay Tabs: only shown once this item has >= 1 recorded craft step */}
      {craft_steps && craft_steps.length > 0 && (
        <div className="flex items-center gap-1 border-b border-[#242128] bg-[#101014] px-3.5 py-1">
          <button
            type="button"
            onClick={() => setOverlayTab("overview")}
            className={`rounded-[3px] px-2.5 py-1 text-[11.5px] font-semibold transition ${
              overlayTab === "overview"
                ? "bg-[#232028] text-[#f0eae0]"
                : "text-[#8a8378] hover:text-[#dbd5ca]"
            }`}
          >
            {isUiRu ? "Обзор" : "Overview"}
          </button>
          <button
            type="button"
            onClick={() => setOverlayTab("craft_log")}
            className={`inline-flex items-center gap-1.5 rounded-[3px] px-2.5 py-1 text-[11.5px] font-semibold transition ${
              overlayTab === "craft_log"
                ? "bg-[#232028] text-[#f0d084]"
                : "text-[#8a8378] hover:text-[#dbd5ca]"
            }`}
          >
            <span>{isUiRu ? "Лог крафта" : "Craft Log"}</span>
            <span className="rounded-full bg-[#382d1b] px-1.5 py-[0.5px] font-mono text-[10px] font-bold text-[#f0d084]">
              {craft_steps.length}
            </span>
          </button>
        </div>
      )}

      {/* Scrollable Body */}
      {overlayTab === "craft_log" && craft_steps && craft_steps.length > 0 ? (() => {
        const startScore = craft_steps[0].prev_score;
        const endScore = craft_steps[craft_steps.length - 1].cur_score;
        const totalDelta = endScore - startScore;
        const totalDeltaStr =
          totalDelta > 0 ? `+${totalDelta}` : totalDelta < 0 ? `${totalDelta}` : "0";
        const totalDeltaCls =
          totalDelta > 0
            ? "border-[#2e6346] bg-[#12261b] text-[#83ebad]"
            : totalDelta < 0
              ? "border-[#6b3036] bg-[#241214] text-[#f29b9b]"
              : "border-[#3c3947] bg-[#191820] text-[#cfc9be]";

        return (
        <div className="min-h-0 flex-1 overflow-y-auto px-3.5 py-2.5 space-y-2.5">
          {/* Top Trajectory Strip */}
          <div className="flex items-center justify-between gap-2 rounded-[4px] border border-[#26232e] bg-[#131218] px-2.5 py-1.5 text-[11px]">
            <div className="flex items-center gap-1.5 font-mono">
              <span className="text-[#8f887d]">
                {isUiRu ? "Итог:" : "Total:"}
              </span>
              <span className="text-[#b8b1a5]">{startScore}</span>
              <span className="text-[#69635a]">→</span>
              <span className="font-semibold text-[#f0dfba]">{endScore}</span>
              <span className={`rounded border px-1.5 py-[0.5px] text-[10.5px] font-semibold ${totalDeltaCls}`}>
                {totalDeltaStr}
              </span>
            </div>
            <span className="text-[10.5px] text-[#7c766c]">
              {isUiRu
                ? `${craft_steps.length} ${
                    craft_steps.length % 10 === 1 && craft_steps.length % 100 !== 11
                      ? "шаг"
                      : craft_steps.length % 10 >= 2 &&
                          craft_steps.length % 10 <= 4 &&
                          (craft_steps.length % 100 < 10 || craft_steps.length % 100 >= 20)
                        ? "шага"
                        : "шагов"
                  } · 60 мин`
                : `${craft_steps.length} ${craft_steps.length === 1 ? "step" : "steps"} · 60m`}
            </span>
          </div>

          {/* Vertical Craft Timeline */}
          <div className="relative">
            {/* Origin Node: Starting State before first orb */}
            <div className="relative flex items-center gap-2.5 pb-2.5">
              <div className="relative flex w-7 shrink-0 justify-center">
                <span className="absolute top-3 bottom-[-18px] left-1/2 w-[1.5px] -translate-x-1/2 bg-[#2c2836]" />
                <span className="relative z-10 flex h-3 w-3 items-center justify-center rounded-full border border-[#5b5469] bg-[#18161f]">
                  <span className="h-1 w-1 rounded-full bg-[#a8a0b5]" />
                </span>
              </div>
              <div className="flex min-w-0 flex-1 items-center justify-between gap-2 text-[11px] text-[#8f887d]">
                <span>{isUiRu ? "Исходный предмет" : "Initial item"}</span>
                <span className="font-mono text-[#aba498]">
                  {isUiRu ? `Оценка ${startScore}/100` : `Score ${startScore}/100`}
                </span>
              </div>
            </div>

            {craft_steps.map((st, stepIdx) => {
              const isLast = stepIdx === craft_steps.length - 1;
              const dStr =
                st.score_delta > 0
                  ? `+${st.score_delta}`
                  : st.score_delta < 0
                    ? `${st.score_delta}`
                    : "0";
              const deltaPillCls =
                st.outcome === "win"
                  ? "border-[#2e6346] bg-[#12261b] text-[#83ebad]"
                  : st.outcome === "miss"
                    ? "border-[#6b3036] bg-[#241214] text-[#f29b9b]"
                    : "border-[#3c3947] bg-[#191820] text-[#cfc9be]";
              const nodeRingCls =
                st.outcome === "win"
                  ? "ring-[#39805a]"
                  : st.outcome === "miss"
                    ? "ring-[#7c373f]"
                    : "ring-[#4a4358]";
              const railLineCls =
                st.outcome === "win"
                  ? "bg-[#2a543d]"
                  : st.outcome === "miss"
                    ? "bg-[#4f262b]"
                    : "bg-[#2e2a38]";
              const cardBorder =
                st.outcome === "win"
                  ? "border-[#244533]"
                  : st.outcome === "miss"
                    ? "border-[#462328]"
                    : "border-[#292633]";
              const verdictTextCls =
                st.outcome === "win"
                  ? "text-[#8ee0af]"
                  : st.outcome === "miss"
                    ? "text-[#e39696]"
                    : "text-[#b8b1a5]";
              const slotsStr =
                st.open_prefixes !== null && st.open_suffixes !== null
                  ? `${st.open_prefixes}P/${st.open_suffixes}S`
                  : null;
              const ageMins = Math.max(0, Math.floor((Date.now() / 1000 - st.ts) / 60));
              const ageStr =
                ageMins < 1
                  ? isUiRu
                    ? "только что"
                    : "just now"
                  : isUiRu
                    ? `${ageMins}м`
                    : `${ageMins}m`;
              const orbLabel = isUiRu
                ? st.orb_name_ru || "Крафт"
                : st.orb_name_en || "Craft";
              const shortText = extractCraftStepCaption(isUiRu ? st.summary_ru : st.summary_en);
              const factors = st.added_factors ?? [];
              const factorLabels = new Set(factors.map((f) => f.label));
              const fallbackAdded = st.added_mods.filter((m) => !factorLabels.has(m));

              return (
                <div
                  key={`${st.step_num}-${stepIdx}`}
                  className={`relative flex items-stretch gap-2.5 ${isLast ? "" : "pb-2.5"}`}
                >
                  {/* Left Timeline Rail + Orb Node */}
                  <div className="relative flex w-7 shrink-0 flex-col items-center">
                    {!isLast && (
                      <span
                        className={`absolute top-7 bottom-[-12px] left-1/2 w-[1.5px] -translate-x-1/2 ${railLineCls}`}
                      />
                    )}
                    <div
                      className={`relative z-10 rounded-[5px] ring-1 ${nodeRingCls}`}
                      title={`#${st.step_num} ${orbLabel}`}
                    >
                      <CurrencyIcon
                        id={st.orb_id || "exalt"}
                        url={st.orb_icon_url}
                        alt={orbLabel}
                      />
                      <span className="absolute -right-1 -bottom-1 flex h-3.5 min-w-3.5 items-center justify-center rounded-full border border-[#2a2733] bg-[#121118] px-0.5 font-mono text-[8.5px] font-bold text-[#c7c0b4]">
                        {st.step_num}
                      </span>
                    </div>
                  </div>

                  {/* Right Step Card */}
                  <div
                    className={`min-w-0 flex-1 rounded-[4px] border ${cardBorder} ${
                      isLast ? "bg-[#17161f]" : "bg-[#131219]"
                    } px-2.5 py-2 text-[12px] space-y-1.5`}
                  >
                    {/* Header: Orb + Score Delta + Slots + Time */}
                    <div className="flex items-center justify-between gap-1.5">
                      <div className="flex min-w-0 items-center gap-1.5">
                        <span className="truncate text-[12px] font-semibold text-[#f0dfba]">
                          {orbLabel}
                        </span>
                        <span
                          className={`shrink-0 rounded border px-1.5 py-[0.5px] font-mono text-[10.5px] font-semibold ${deltaPillCls}`}
                        >
                          {dStr}
                        </span>
                        <span className="shrink-0 font-mono text-[10.5px] text-[#9c958a]">
                          → {st.cur_score}
                        </span>
                      </div>
                      <div className="flex shrink-0 items-center gap-1.5">
                        {slotsStr && (
                          <span className="rounded bg-[#1e1c26] px-1.5 py-[0.5px] font-mono text-[10px] text-[#a39c90]">
                            {slotsStr}
                          </span>
                        )}
                        <span className="text-[10px] text-[#787268]">{ageStr}</span>
                      </div>
                    </div>

                    {/* Short Outcome Caption */}
                    {shortText && (
                      <div className={`text-[11px] leading-snug ${verdictTextCls}`}>
                        {shortText}
                      </div>
                    )}

                    {/* Added Mods with Tier Badge & Roll Scale */}
                    {(factors.length > 0 || fallbackAdded.length > 0) && (
                      <div className="space-y-1 border-t border-[#221f2a] pt-1.5">
                        {factors.map((f, fIdx) => {
                          const rowSt = ROLL_ROW[f.quality];
                          const rollPct = f.roll_pct ?? null;
                          const minLbl =
                            f.min_value != null
                              ? `${f.is_avg_bounds ? "~" : ""}${fmtNum(f.min_value)}`
                              : undefined;
                          const maxLbl =
                            f.max_value != null
                              ? `${f.is_avg_bounds ? "~" : ""}${fmtNum(f.max_value)}`
                              : undefined;
                          return (
                            <div
                              key={fIdx}
                              title={f.label.length > 34 ? f.label : undefined}
                              className={`flex items-center justify-between gap-2 rounded-[3px] px-1.5 py-1 text-[11.5px] ${rowSt.rowBg}`}
                            >
                              <div className="flex min-w-0 items-center gap-1.5">
                                <ModStripe
                                  colorClass={rowSt.stripe}
                                  tooltip={stripeTooltipForQuality(f.quality, isUiRu)}
                                  below={false}
                                />
                                {(f.tier !== null ||
                                  f.affix_kind === "prefix" ||
                                  f.affix_kind === "suffix" ||
                                  f.affix_kind === "implicit" ||
                                  f.affix_kind === "enchant") && (
                                  <AffixTierBadge
                                    affixKind={f.affix_kind}
                                    tier={f.tier}
                                    itemIlvl={item.item_level}
                                    ru={isUiRu}
                                    below={false}
                                  />
                                )}
                                <span className={`line-clamp-2 leading-[1.3] ${rowSt.text}`}>
                                  {shortenPresenceLabel(f.label)}
                                </span>
                              </div>
                              {rollPct !== null && (
                                <RollFloatBar
                                  pct={rollPct}
                                  minLabel={minLbl}
                                  maxLabel={maxLbl}
                                  tierBands={f.tier_bands}
                                  activeTier={f.tier}
                                  itemIlvl={item.item_level}
                                  isAvgBounds={f.is_avg_bounds}
                                  tooltipBelow={false}
                                  allowGold={f.quality !== "weak"}
                                />
                              )}
                            </div>
                          );
                        })}
                        {fallbackAdded.map((m, mIdx) => (
                          <div
                            key={`fb-${mIdx}`}
                            className="rounded-[3px] bg-[#16211b]/60 px-2 py-1 text-[11.5px] text-[#9be8ba]"
                          >
                            {m.startsWith("+") ? m : `+ ${m}`}
                          </div>
                        ))}
                      </div>
                    )}

                    {st.removed_mods.length > 0 && (
                      <div className="space-y-1 border-t border-[#221f2a] pt-1.5">
                        {st.removed_mods.map((rm, rIdx) => (
                          <div
                            key={rIdx}
                            title={rm}
                            className="flex items-center gap-1.5 rounded-[3px] bg-[#241316]/65 px-1.5 py-1 text-[11px] text-[#d98a8f]"
                          >
                            <span className="h-[14px] w-[2px] shrink-0 rounded-full bg-[#b84b54]" />
                            <span className="inline-flex h-[16px] w-[16px] shrink-0 items-center justify-center rounded-[2px] border border-[#6e343a]/70 bg-[#2d1518] font-mono text-[10px] font-bold leading-none text-[#e8959a]">
                              −
                            </span>
                            <span className="min-w-0 flex-1 line-clamp-2 leading-[1.3] line-through opacity-85">
                              {shortenPresenceLabel(rm)}
                            </span>
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
        );
      })() : (
      <div className="min-h-0 flex-1 overflow-y-auto px-3.5 py-2.5 space-y-2.5">
        {/* Build Fit Strip (only shown when active build matches/warns) */}
        {build_fit && build_fit.notes.length > 0 && (
          <div className="rounded-[4px] border border-[#2d3642] bg-[#12171f] px-2.5 py-1.5 space-y-0.5">
            <div className="text-[10px] font-bold uppercase tracking-wider text-[#7ca4cc]">
              {t.buildFitLabel}: {build_fit.build_name}
            </div>
            {build_fit.notes.map((n, i) => (
              <div
                key={i}
                className={`text-xs ${
                  n.kind === "positive"
                    ? "text-[#78e0a1]"
                    : n.kind === "warning"
                      ? "text-[#f28d8d]"
                      : "text-[#b8b1a6]"
                }`}
              >
                • {n.text}
              </div>
            ))}
          </div>
        )}

        {activeVerdict.from_ai ? (
          <div className="rounded-r-[3px] border-l-2 border-[#d4b06a]/80 bg-[#191611] px-2.5 py-1.5 text-[12.5px] leading-snug text-[#e2dcd1]">
            <span className="mr-1.5 inline-flex items-center gap-1 font-semibold text-[#e9c983]">
              <Sparkles className="h-3 w-3 shrink-0" />
              {isUiRu ? "AI вердикт:" : "AI verdict:"}
            </span>
            <span>{activeVerdict.summary}</span>
          </div>
        ) : liveTradeSummary ? (
          <p
            className={`text-[12.5px] leading-snug ${
              demotedByCheapTrade ? "text-[#e6b8bc]" : "text-[#c6e8d4]"
            }`}
          >
            {liveTradeSummary}
          </p>
        ) : (
          <p className="text-[12.5px] leading-snug text-[#d4cec3]">{activeVerdict.summary}</p>
        )}

        {/* Unidentified Unique Possible Candidates (0ms offline from poe2scout cache) */}
        {item.unidentified &&
          item.rarity === "unique" &&
          possible_uniques &&
          possible_uniques.length > 0 && (
            <div className="space-y-1 rounded-[4px] border border-[#3d2d1d] bg-[#171310] px-2.5 py-2">
              <div className="flex items-center justify-between text-[10px] font-bold uppercase tracking-wider text-[#d98a4a]">
                <span>
                  {isUiRu
                    ? `Возможные уники (${item.base_type})`
                    : `Possible uniques (${item.base_type})`}
                </span>
                <span className="font-normal text-[#8f887d]">poe2scout</span>
              </div>
              <div className="space-y-0.5">
                {possible_uniques.map((cand, i) => {
                  const isValuable = cand.exalted_value >= minThreshold;
                  const priceLabel =
                    cand.divine_value >= 1
                      ? `~${cand.divine_value >= 10 ? cand.divine_value.toFixed(0) : cand.divine_value.toFixed(1)} div`
                      : `~${fmtExNum(cand.exalted_value)} ex`;
                  return (
                    <div
                      key={i}
                      className="flex items-center justify-between gap-2 text-[12px]"
                    >
                      <span
                        className={`truncate ${
                          isValuable ? "font-medium text-[#f2b372]" : "text-[#a8a095]"
                        }`}
                      >
                        {cand.name}
                      </span>
                      <span
                        className={`shrink-0 font-mono text-[11.5px] tabular-nums ${
                          isValuable ? "font-bold text-[#f0d084]" : "text-[#7a746a]"
                        }`}
                      >
                        {priceLabel}
                      </span>
                    </div>
                  );
                })}
              </div>
            </div>
          )}

        {/* Per-Mod Score Breakdown with Trade Filter Checkboxes */}
        {modListFactors.length > 0 && (() => {
          const allMerged = mergeDuplicateModFactors(modListFactors, itemModSet);
          const addedSet = new Set(!diffDismissed && craft_diff ? craft_diff.added_mods : []);
          const changedMap = new Map(
            !diffDismissed && craft_diff
              ? craft_diff.changed_mods.map((c) => [c.mod_text, c.prev_text])
              : []
          );
          // Never clip Penalty rows or NEW/changed craft-diff rows behind the 7-row cap.
          const pinnedRows = allMerged.filter(
            (r) =>
              r.factor.quality === "penalty" ||
              r.allKeys.some((k) => addedSet.has(k) || changedMap.has(k))
          );
          const pinnedSet = new Set(pinnedRows);
          const otherRows = allMerged.filter((r) => !pinnedSet.has(r));
          const keptSet = new Set([
            ...otherRows.slice(0, Math.max(1, 7 - pinnedRows.length)),
            ...pinnedRows,
          ]);
          const mergedRows = allMerged.filter((r) => keptSet.has(r));
          const hasAnyCheckbox =
            !isWaystone &&
            mergedRows.some(({ factor: f, tradeKey }) => {
              const inDps = isIncludedInWeaponDps(tradeKey, f.points, f.quality);
              return (
                itemModSet.has(tradeKey) &&
                !(isTablet && f.affix_kind === "implicit") &&
                !inDps &&
                !isLocalWeaponFilterMod(tradeKey) &&
                !isLocalArmourDefenceMod(tradeKey)
              );
            });
          const hasAnyTier = mergedRows.some(
            ({ factor: f }) =>
              f.tier !== null ||
              f.affix_kind === "prefix" ||
              f.affix_kind === "suffix" ||
              f.affix_kind === "implicit" ||
              f.affix_kind === "enchant"
          );
          return (
          <div className="space-y-1 border-t border-[#232026] pt-2">
            {!diffDismissed && craft_diff && (
              <div
                className={`mb-1.5 flex items-center justify-between gap-2 rounded-[3px] border px-2 py-1 text-[11.5px] font-medium ${
                  craft_diff.outcome === "win"
                    ? "border-[#2e6346] bg-[#12261b] text-[#83ebad]"
                    : craft_diff.outcome === "miss"
                      ? "border-[#6b3036] bg-[#241214] text-[#f29b9b]"
                      : "border-[#3c3947] bg-[#191820] text-[#cfc9be]"
                }`}
              >
                <span className="truncate">
                  {isUiRu ? craft_diff.summary_ru : craft_diff.summary_en}
                </span>
                <button
                  type="button"
                  onClick={() => setDiffDismissed(true)}
                  className="shrink-0 opacity-70 hover:opacity-100"
                  aria-label="Dismiss diff"
                >
                  <X className="h-3 w-3" />
                </button>
              </div>
            )}
            {mergedRows.map(({ factor: f, tradeKey, allKeys, parts }, idx) => {
              const st = ROLL_ROW[f.quality];
              const inDps = isIncludedInWeaponDps(tradeKey, f.points, f.quality);
              const rawDisplayLabel = itemModSet.has(tradeKey)
                ? f.label
                : formatSyntheticLabel(f.label, isUiRu);
              const displayLabel = shortenPresenceLabel(rawDisplayLabel);
              const pts = inDps
                ? isUiRu
                  ? "в DPS"
                  : "in DPS"
                : f.points > 0
                  ? `+${f.points}`
                  : `${f.points}`;
              const isFilterable =
                !isWaystone &&
                !(isTablet && f.affix_kind === "implicit") &&
                itemModSet.has(tradeKey) &&
                !inDps &&
                !isLocalWeaponFilterMod(tradeKey) &&
                !isLocalArmourDefenceMod(tradeKey);
              const checked = allKeys.some((k) => selectedMods.includes(k));
              const rollPct = f.roll_pct ?? null;
              const addedKeysInRow = allKeys.filter((k) => addedSet.has(k));
              const isNewMod = addedKeysInRow.length > 0 && addedKeysInRow.length === allKeys.length;
              const isHybridBoosted = addedKeysInRow.length > 0 && addedKeysInRow.length < allKeys.length;
              const prevChangedText = allKeys.map((k) => changedMap.get(k)).find(Boolean);
              const changedTooltip = prevChangedText
                ? `${isUiRu ? "Было" : "Was"}: ${prevChangedText}`
                : isHybridBoosted
                  ? `${isUiRu ? "Добавлено" : "Added"}: ${addedKeysInRow.join(" + ")}`
                  : undefined;
              const mergedTooltip =
                parts.length > 1
                  ? parts
                      .map((p) => {
                        const tStr = p.tier !== null ? `T${p.tier} ` : "";
                        const hStr = p.is_hybrid ? (isUiRu ? " (гиб.)" : " (hyb.)") : "";
                        return `${tStr}${p.label}${hStr}`;
                      })
                      .join(" + ")
                  : undefined;

              return (
                <div
                  key={idx}
                  title={
                    changedTooltip
                      ? changedTooltip
                      : displayLabel !== rawDisplayLabel || rawDisplayLabel.length > 34
                        ? rawDisplayLabel
                        : undefined
                  }
                  className={`relative flex items-center justify-between gap-2 rounded-[3px] px-1.5 py-1 text-[12px] ${st.rowBg}`}
                >
                  <div className="flex min-w-0 items-center gap-1.5">
                    <ModStripe
                      colorClass={st.stripe}
                      tooltip={stripeTooltipForQuality(f.quality, isUiRu)}
                      below={idx === 0}
                    />
                    {f.points >= 0 && (
                      <>
                        {isFilterable ? (
                          <TradeCheckbox
                            checked={checked}
                            onChange={() => toggleMod(tradeKey, allKeys)}
                            title={
                              isUiRu
                                ? "Включить этот мод в фильтр PoE Trade"
                                : "Include this mod in PoE Trade filter"
                            }
                          />
                        ) : hasAnyCheckbox ? (
                          <span className="h-3.5 w-3.5 shrink-0" />
                        ) : null}
                        {f.tier !== null ||
                        f.affix_kind === "prefix" ||
                        f.affix_kind === "suffix" ||
                        f.affix_kind === "implicit" ||
                        f.affix_kind === "enchant" ? (
                          <AffixTierBadge
                            tier={f.tier}
                            affixKind={f.affix_kind}
                            mergedParts={parts.length > 1 ? parts : undefined}
                            itemIlvl={item.item_level}
                            ru={isUiRu}
                            below={idx === 0}
                          />
                        ) : hasAnyTier ? (
                          <span className="w-[34px] shrink-0" />
                        ) : null}
                      </>
                    )}
                    {isNewMod && (
                      <span
                        className={`inline-flex h-[16px] shrink-0 items-center rounded-[3px] border px-1 font-mono text-[9.5px] font-bold uppercase leading-none ${
                          f.quality === "top" || f.quality === "good"
                            ? "border-[#2c6644] bg-[#142b1e] text-[#78e8a3]"
                            : f.quality === "weak"
                              ? "border-[#5c3036] bg-[#261417] text-[#e3969b]"
                              : "border-[#454152] bg-[#201e26] text-[#d4cec3]"
                        }`}
                      >
                        NEW
                      </span>
                    )}
                    {(prevChangedText || isHybridBoosted) && (
                      <span className="inline-flex h-[16px] shrink-0 items-center rounded-[3px] border border-[#2f4b6b] bg-[#152436] px-1 font-mono text-[9.5px] font-bold leading-none text-[#8bc2f5]">
                        ↻
                      </span>
                    )}
                    <span className={`truncate ${st.text}`}>{displayLabel}</span>
                  </div>
                  <span className="shrink-0">
                    {f.points < 0 ? (
                      <span className="font-mono text-[11px] font-bold text-[#f28d8d]">{pts}</span>
                    ) : rollPct !== null ? (
                      <RollFloatBar
                        pct={rollPct}
                        minLabel={
                          f.min_value != null
                            ? f.is_avg_bounds
                              ? `~${Math.round(f.min_value)}`
                              : fmtNum(f.min_value)
                            : undefined
                        }
                        maxLabel={
                          f.max_value != null
                            ? f.is_avg_bounds
                              ? `~${Math.round(f.max_value)}`
                              : fmtNum(f.max_value)
                            : undefined
                        }
                        tierBands={f.tier_bands}
                        activeTier={f.tier}
                        itemIlvl={item.item_level}
                        isAvgBounds={f.is_avg_bounds}
                        customTooltip={mergedTooltip}
                        tooltipBelow={idx === 0}
                        allowGold={f.quality !== "weak"}
                      />
                    ) : inDps ? (
                      <span className="font-mono text-[11px] text-[#85a8cc]">{pts}</span>
                    ) : null}
                  </span>
                </div>
              );
            })}
            {!diffDismissed && craft_diff && craft_diff.removed_mods.length > 0 && (
              <div className="space-y-1 pt-1">
                {craft_diff.removed_mods.slice(0, 2).map((rm, i) => (
                  <div
                    key={`rm-${i}`}
                    title={rm}
                    className="flex items-center gap-1.5 rounded-[3px] bg-[#241316]/55 px-1.5 py-0.5 text-[11px] text-[#c77d82]"
                  >
                    <span className="inline-flex h-[15px] w-[15px] shrink-0 items-center justify-center rounded-[2px] border border-[#6e343a]/60 bg-[#2d1518] font-mono text-[10px] font-bold leading-none text-[#e08b90]">
                      −
                    </span>
                    <span className="truncate line-through opacity-85">
                      {shortenPresenceLabel(rm)}
                    </span>
                  </div>
                ))}
              </div>
            )}
          </div>
          );
        })()}

        {/* Unique Mods & Roll Quality with Trade Filter Checkboxes */}
        {verdict.score_breakdown.length === 0 &&
          item.rarity === "unique" &&
          item.mods.length > 0 && (() => {
            const visibleUniqueMods = item.mods
              .filter((m) => m.kind !== "rune")
              .slice(0, 7);
            const hasAnyUniqueCheckbox = visibleUniqueMods.some((m) => isUniqueModFilterable(m));
            return (
            <div className="space-y-1 border-t border-[#232026] pt-2">
              {visibleUniqueMods.map((m, idx) => {
                  const isFilterable = isUniqueModFilterable(m);
                  const isVarJewelMod = isUniqueJewel && isVariableUniqueJewelMod(m.text);
                  const checked = selectedMods.includes(m.text);
                  const stripe = m.is_overroll
                    ? "bg-[#e3b95d]"
                    : (m.roll_pct !== null && m.roll_pct >= 80) || isVarJewelMod
                      ? "bg-[#4eb87a]"
                      : m.roll_pct !== null && m.roll_pct <= 25
                        ? "bg-[#4f4b44]"
                        : "bg-[#6d85a3]";
                  const stripeTip = m.is_overroll
                    ? isUiRu
                      ? "Сверх максимума (сфера Ваал)"
                      : "Vaal overroll above max range"
                    : m.roll_pct !== null && m.roll_pct >= 80
                      ? isUiRu
                        ? `Высокий ролл (${m.roll_pct}% от максимума)`
                        : `High roll (${m.roll_pct}% of max range)`
                      : m.roll_pct !== null && m.roll_pct <= 25
                        ? isUiRu
                          ? `Низкий ролл (${m.roll_pct}% от диапазона)`
                          : `Low roll (${m.roll_pct}% of range)`
                        : m.roll_pct !== null
                          ? isUiRu
                            ? `Средний ролл (${m.roll_pct}% от диапазона)`
                            : `Mid roll (${m.roll_pct}% of range)`
                          : isVarJewelMod || (isUniqueJewel && isFilterable)
                            ? isUiRu
                              ? "Вариативный мод самоцвета (влияет на цену)"
                              : "Variable unique jewel mod (affects price)"
                            : isUiRu
                              ? "Фиксированный мод уника (не роллится)"
                              : "Fixed unique mod (no roll range)";
                  const rowBg = m.is_overroll
                    ? "bg-[#261f12]/90"
                    : (m.roll_pct !== null && m.roll_pct >= 80) || isVarJewelMod
                      ? "bg-[#122018]/75"
                      : "bg-[#15151a]/60";
                  const textCls = m.is_overroll
                    ? "text-[#f2d68d] font-medium"
                    : (m.roll_pct !== null && m.roll_pct >= 80) || isVarJewelMod
                      ? "text-[#b6eccb]"
                      : m.kind === "implicit"
                        ? "text-[#b5afa5]"
                        : "text-[#d4cec3]";
                  const badgeText = m.is_overroll
                    ? "MAX+"
                    : m.roll_pct !== null
                      ? `${m.roll_pct}%`
                      : null;
                  const badgeCls = m.is_overroll
                    ? "text-[#f0c766]"
                    : m.roll_pct !== null && m.roll_pct >= 80
                      ? "text-[#63d491]"
                      : m.roll_pct !== null && m.roll_pct <= 25
                        ? "text-[#7a746a]"
                        : "text-[#9fb3cc]";

                  const ru = isUiRu;
                  const uniqBounds = (() => {
                    if (!m.roll_range) {
                      return { lo: undefined, hi: undefined, fullRange: undefined };
                    }
                    if (m.roll_range.includes("/")) {
                      const parts = m.roll_range.split("/").map((s) => s.trim());
                      const parsed = parts
                        .map((p) => p.split("-").map((n) => Number.parseFloat(n.trim())))
                        .filter((pair) => pair.length === 2 && !Number.isNaN(pair[0]) && !Number.isNaN(pair[1]));
                      if (parsed.length === 2) {
                        const avgMin = Math.round((parsed[0][0] + parsed[1][0]) / 2);
                        const avgMax = Math.round((parsed[0][1] + parsed[1][1]) / 2);
                        return {
                          lo: `~${avgMin}`,
                          hi: `~${avgMax}`,
                          fullRange: parts.map((p) => p.replace("-", "–")).join(" / "),
                        };
                      }
                      return {
                        lo: parts[0]?.split("-")[0]?.trim(),
                        hi: parts[parts.length - 1]?.split("-").pop()?.trim(),
                        fullRange: parts.map((p) => p.replace("-", "–")).join(" / "),
                      };
                    }
                    const pairMatch = /^([+-]?\d+(?:\.\d+)?)\s*[-–]\s*([+-]?\d+(?:\.\d+)?)$/.exec(
                      m.roll_range.trim()
                    );
                    const lo = pairMatch ? pairMatch[1] : undefined;
                    const hi = pairMatch ? pairMatch[2] : undefined;
                    return { lo, hi, fullRange: lo && hi ? `${lo}..${hi}` : undefined };
                  })();

                  return (
                    <div
                      key={idx}
                      title={m.text.length > 34 ? m.text : undefined}
                      className={`relative flex items-center justify-between gap-2 rounded-[3px] px-1.5 py-1 text-[12.5px] ${rowBg}`}
                    >
                      <div className="flex min-w-0 items-center gap-1.5">
                        <ModStripe
                          colorClass={stripe}
                          tooltip={stripeTip}
                          below={idx === 0}
                        />
                        {isFilterable ? (
                          <TradeCheckbox
                            checked={checked}
                            onChange={() => toggleMod(m.text)}
                            title={
                              ru
                                ? "Включить этот мод в фильтр PoE Trade"
                                : "Include this mod in PoE Trade filter"
                            }
                          />
                        ) : hasAnyUniqueCheckbox ? (
                          <span className="h-3.5 w-3.5 shrink-0" />
                        ) : null}
                        {m.kind === "implicit" && (
                          <span className="shrink-0 rounded bg-[#222028] px-1 py-0.5 text-[10px] font-medium leading-none text-[#9c958a]">
                            {ru ? "собств." : "impl."}
                          </span>
                        )}
                        <span className={`truncate ${textCls}`}>{m.text}</span>
                      </div>
                      {m.roll_pct !== null ? (
                        <RollFloatBar
                          pct={m.is_overroll ? 100 : m.roll_pct}
                          minLabel={uniqBounds.lo}
                          maxLabel={m.is_overroll ? "MAX+" : uniqBounds.hi}
                          tooltipBelow={idx === 0}
                          overroll={m.is_overroll}
                          customTooltip={
                            uniqBounds.fullRange
                              ? m.is_overroll
                                ? isUiRu
                                  ? `Сверх макс. (Ваал): норма ${uniqBounds.fullRange}`
                                  : `Vaal overroll: normal ${uniqBounds.fullRange}`
                                : isUiRu
                                  ? `Ролл: ${m.roll_pct}% (диапазон ${uniqBounds.fullRange})`
                                  : `Roll: ${m.roll_pct}% (range ${uniqBounds.fullRange})`
                              : undefined
                          }
                        />
                      ) : badgeText ? (
                        <span className={`shrink-0 font-mono text-xs font-bold ${badgeCls}`}>
                          {badgeText}
                        </span>
                      ) : null}
                    </div>
                  );
                })}
            </div>
            );
          })()}

        {/* Live Trade API Result Strip */}
        {(tradeError || aiError) && (
          <div className="rounded-[3px] border border-[#6b3034] bg-[#211113] px-2.5 py-1.5 text-xs text-[#f28d8d]">
            {aiError ?? tradeError}
          </div>
        )}
        {tradeResult && (() => {
          const fewListings = tradeResult.sample_count < 3 || tradeResult.total_matches < 10;
          const wideSpread =
            !fewListings &&
            tradeResult.min_exalted > 0 &&
            tradeResult.max_exalted > tradeResult.min_exalted * 4.0 &&
            tradeResult.max_exalted - tradeResult.min_exalted >= 15;
          const reliable = !fewListings && !wideSpread && tradeResult.min_exalted > 0;
          const minPriceStr = fmtTradePrice(tradeResult.min_exalted);
          const medPriceStr = fmtTradePrice(tradeResult.median_exalted);
          const maxPriceStr = fmtTradePrice(tradeResult.max_exalted);
          const ru = isUiRu;
          const baseFilters = tradeResult.base_filters ?? [];

          return (
            <div className="rounded-[4px] border border-[#3d3426] bg-[#171513] px-3 py-2 text-xs space-y-1">
              <div className="flex items-center justify-between gap-2">
                {tradeResult.sample_count > 0 ? (
                  <div className={`group relative ${tradeFiltersDirty ? "opacity-60" : ""}`}>
                    <span className="cursor-help font-bold text-[#f0d084] underline decoration-[#5a4e38] decoration-dotted underline-offset-2">
                      {reliable ? (
                        minPriceStr === medPriceStr ? (
                          <>{medPriceStr}</>
                        ) : ru ? (
                          <>
                            От {minPriceStr}{" "}
                            <span className="font-normal text-[#8f887d]">·</span> Медиана{" "}
                            {medPriceStr}
                          </>
                        ) : (
                          <>
                            From {minPriceStr}{" "}
                            <span className="font-normal text-[#8f887d]">·</span> Median{" "}
                            {medPriceStr}
                          </>
                        )
                      ) : minPriceStr === maxPriceStr ? (
                        <>{medPriceStr}</>
                      ) : (
                        <>
                          {minPriceStr} – {maxPriceStr}{" "}
                          <span className="font-normal text-[#b5afa5]">
                            ({t.tradeMedian} {medPriceStr})
                          </span>
                        </>
                      )}
                    </span>
                    {tradeResult.listings.length > 0 && (() => {
                      const isInstantMode = tradeResult.status_option === "securable";
                      return (
                        <div className="pointer-events-none absolute bottom-full left-0 z-50 mb-2 w-[290px] rounded-[4px] border border-[#3d3745] bg-[#141319] p-2 text-[11px] leading-snug text-[#d4cec3] opacity-0 shadow-[0_12px_32px_rgba(0,0,0,0.95)] transition-opacity duration-150 group-hover:opacity-100">
                          <div className="mb-1 flex items-center justify-between border-b border-[#272430] pb-1 text-[10px] font-semibold uppercase tracking-wider text-[#9c958a]">
                            <span>{ru ? "Первые лоты Trade" : "Top Trade listings"}</span>
                            <span>
                              {isInstantMode ? (ru ? "Выкуп · " : "Instant · ") : ""}
                              {tradeResult.listings.length}
                            </span>
                          </div>
                          <div className="space-y-0.5 font-mono">
                            {tradeResult.listings.slice(0, 8).map((l, idx) => {
                              const isTrimmed = idx < tradeResult.trimmed_outliers;
                              const isEx =
                                l.price_currency.toLowerCase() === "exalted" ||
                                l.price_currency.toLowerCase() === "ex";
                              const age = formatRelativeAge(l.indexed, ru);
                              return (
                                <div
                                  key={idx}
                                  className={`flex items-center justify-between gap-2 ${
                                    isTrimmed ? "text-[#6e6860] line-through" : "text-[#e3ddd2]"
                                  }`}
                                >
                                  <span className="truncate">
                                    {l.price_amount} {l.price_currency}
                                    {!isEx && (
                                      <span className="ml-1 text-[10px] text-[#8f887d]">
                                        (≈{fmtExNum(l.exalted_equivalent)} ex)
                                      </span>
                                    )}
                                  </span>
                                  <span className="flex shrink-0 items-center gap-1.5 text-[10px]">
                                    {l.ilvl ? (
                                      <span className="text-[#7c766d]">i{l.ilvl}</span>
                                    ) : null}
                                    {(l.sockets ?? 0) > 0 && (
                                      <span className="text-[#85a8cc]">{l.sockets}◇</span>
                                    )}
                                    {l.corrupted && (
                                      <span className="text-[#e07b7b]">Vaal</span>
                                    )}
                                    {l.has_enchant && (
                                      <span className="text-[#b895e0]">Ench</span>
                                    )}
                                    {age && (
                                      <span className={age.stale ? "text-[#7a6b65]" : "text-[#9c958a]"}>
                                        {age.text}
                                      </span>
                                    )}
                                    {!isInstantMode && (
                                      <span className="text-[#8f887d]">{l.status}</span>
                                    )}
                                  </span>
                                </div>
                              );
                            })}
                          </div>
                          {tradeResult.trimmed_outliers > 0 && (
                            <div className="mt-1.5 border-t border-[#272430] pt-1 font-sans text-[10px] text-[#7f786e]">
                              {ru
                                ? `Зачёркнуто: ${tradeResult.trimmed_outliers} самых дешёвых (от прайсфиксеров)`
                                : `Crossed out: ${tradeResult.trimmed_outliers} cheapest (price-fixer trim)`}
                            </div>
                          )}
                        </div>
                      );
                    })()}
                  </div>
                ) : (
                  <span className="text-[#a7a095]">
                    {tradeResult.total_matches > 0
                      ? ru
                        ? "Первые лоты уже выкуплены · Откройте Trade"
                        : "Top listings just sold · Open Trade"
                      : t.tradeNoMatches}
                  </span>
                )}
                <div className="flex shrink-0 items-center gap-2">
                  {tradeFiltersDirty && (
                    <button
                      type="button"
                      onClick={() => void handleTradeSearch()}
                      disabled={tradeLoading || tradeCooldown > 0}
                      className="rounded-[3px] border border-[#8c6e35] bg-[#2a2112] px-1.5 py-[1px] text-[10.5px] font-semibold text-[#f2d282] transition hover:bg-[#382b16] disabled:opacity-50"
                    >
                      {tradeLoading ? "..." : ru ? "Обновить" : "Re-search"}
                    </button>
                  )}
                  <button
                    onClick={() => void api.openUrl(tradeResult.trade_url)}
                    className="flex shrink-0 items-center gap-1 text-[11px] font-semibold text-[#e9c983] hover:underline"
                  >
                    {t.tradeOpenSite}
                    <ExternalLink className="h-3 w-3" />
                  </button>
                </div>
              </div>
              <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[#8f887d]">
                <span className="flex flex-wrap items-center gap-1.5">
                  <span>
                    {tradeResult.total_matches}{" "}
                    {ru
                      ? "лотов"
                      : tradeResult.total_matches === 1
                        ? "listing"
                        : "listings"}
                    {tradeResult.trimmed_outliers > 0
                      ? ` · ${tradeResult.trimmed_outliers} ${t.tradeTrimmed}`
                      : ""}
                    {baseFilters.length > 0 ? ` · ${baseFilters.join(" · ")}` : ""}
                    {tradeResult.sample_count > 0 && fewListings
                      ? ru
                        ? " · мало аналогов"
                        : " · few listings"
                      : tradeResult.sample_count > 0 && wideSpread
                        ? ru
                          ? " · большой разброс"
                          : " · wide spread"
                        : ""}
                  </span>
                </span>
                <div className="flex items-center gap-1.5">
                  {item.rarity === "rare" && item.base_type && (
                    <TradePillTip
                      tip={
                        ru
                          ? `Искать строго по базе «${item.base_type}», а не по всей категории`
                          : `Filter strictly to ${item.base_type} instead of the whole category`
                      }
                    >
                      <button
                        type="button"
                        onClick={handleToggleBaseOnly}
                        disabled={tradeLoading || tradeCooldown > 0}
                        className={`rounded-[3px] border px-1.5 py-[1px] text-[10px] font-medium transition disabled:opacity-50 ${
                          thisBaseOnly
                            ? "border-[#8c6e35] bg-[#261e11] text-[#f0cf82]"
                            : "border-[#2f2c36] bg-[#16151c] text-[#9c958a] hover:border-[#4a4452] hover:text-[#dfd9ce]"
                        }`}
                      >
                        {ru ? "Только база" : "This base"}
                      </button>
                    </TradePillTip>
                  )}
                  <TradePillTip
                    tip={
                      ru
                        ? "Выкуп: только мгновенная покупка. Все: выкуп + обычные онлайн-лоты"
                        : "Instant: instant buyout only. All: buyout + regular online listings"
                    }
                  >
                    <span className="inline-flex overflow-hidden rounded-[3px] border border-[#2f2c36] bg-[#141319] text-[10px]">
                      <button
                        type="button"
                        onClick={() => handleToggleTradeStatus("securable")}
                        disabled={tradeLoading || tradeCooldown > 0}
                        className={`px-1.5 py-[1px] font-medium transition disabled:opacity-50 ${
                          tradeStatus === "securable"
                            ? "bg-[#2a2214] text-[#f0cf82]"
                            : "text-[#8f887d] hover:text-[#dfd9ce]"
                        }`}
                      >
                        {ru ? "Выкуп" : "Instant"}
                      </button>
                      <button
                        type="button"
                        onClick={() => handleToggleTradeStatus("available")}
                        disabled={tradeLoading || tradeCooldown > 0}
                        className={`border-l border-[#2f2c36] px-1.5 py-[1px] font-medium transition disabled:opacity-50 ${
                          tradeStatus === "available"
                            ? "bg-[#2a2214] text-[#f0cf82]"
                            : "text-[#8f887d] hover:text-[#dfd9ce]"
                        }`}
                      >
                        {ru ? "Все" : "All"}
                      </button>
                    </span>
                  </TradePillTip>
                  {tradeResult.sample_count === 0 && tradeStatus === "securable" && (
                    <button
                      type="button"
                      onClick={() => handleToggleTradeStatus("available")}
                      disabled={tradeLoading || tradeCooldown > 0}
                      className="font-semibold text-[#e9c983] hover:underline disabled:cursor-not-allowed disabled:opacity-50"
                    >
                      {ru ? "Показать все" : "Try All"}
                    </button>
                  )}
                  {tradeResult.sample_count === 0 && selectedMods.length > 1 && (
                    <button
                      onClick={handleRelaxAndRetry}
                      disabled={tradeLoading || tradeCooldown > 0}
                      className="font-semibold text-[#e9c983] hover:underline disabled:cursor-not-allowed disabled:opacity-50"
                    >
                      {t.tradeRelaxRetry}
                    </button>
                  )}
                </div>
              </div>
            </div>
          );
        })()}

        {/* Deterministic CraftPlan with currency icons & live prices (never overwritten by LLM hallucinations) */}
        {(() => {
          if (craft_plan && (craft_plan.primary.length > 0 || (craft_plan.advanced?.length ?? 0) > 0)) {
            if (effectiveAction === "trash") {
              return null;
            }
            // Live-Trade ROI filter: hide expensive finishing steps (e.g. ~5.5 ex Vaal / ~2.2 ex Scraps)
            // when live Trade confirms the whole item is worth too little to justify the currency cost.
            const liveMed =
              tradeResult && tradeResult.sample_count > 0 && tradeResult.median_exalted > 0
                ? tradeResult.median_exalted
                : null;
            const keepStep = (step: CraftStep) => {
              if (liveMed === null) return true;
              const isFinishStep = ["Q", "R", "A", "F"].includes(step.tag);
              if (isFinishStep && liveMed < Math.max(minThreshold * 2, 10)) {
                return false;
              }
              if (step.price_ex && step.price_ex > liveMed * 0.4) {
                return false;
              }
              return true;
            };
            const filteredPrimary = craft_plan.primary.filter(keepStep);
            const filteredAdvanced = (craft_plan.advanced ?? []).filter(keepStep);
            if (filteredPrimary.length === 0 && filteredAdvanced.length === 0) {
              return null;
            }
            return (
              <CraftPlanBlock
                plan={{ primary: filteredPrimary, advanced: filteredAdvanced }}
                ru={isUiRu}
                fmtPrice={fmtAdaptivePrice}
              />
            );
          }
          // Only fall back to legacy CraftAdviceBlock when Cloud AI provided custom non-trash advice;
          // when deterministic CraftPlan intentionally returned empty on Rare/Magic gear, don't leak old NEXT STEPS.
          const displayedCraft = activeVerdict.from_ai
            ? sanitizeCraftText(activeVerdict.craft_advice)
            : null;
          return displayedCraft ? (
            <CraftAdviceBlock advice={displayedCraft} lang={isUiRu ? "ru" : "en"} />
          ) : null;
        })()}
      </div>
      )}

      {/* Footer */}
      <div className="flex shrink-0 items-center justify-between gap-2 border-t border-[#232026] bg-[#0c0c10] px-3.5 py-1.5">
        <div className="flex items-center gap-1.5">
          {!(item.rarity === "currency" && market_price !== null) && (
            <div
              className={`inline-flex h-[22px] items-stretch rounded-[3px] border transition ${
                tradeFiltersDirty
                  ? "border-[#b88f3d] bg-[#2a2010] shadow-[0_0_6px_rgba(212,176,106,0.2)]"
                  : "border-[#54462f] bg-[#1d1812]"
              }`}
            >
              <div className="group relative flex">
                <button
                  type="button"
                  onClick={() => void handleTradeSearch()}
                  disabled={tradeLoading || tradeCooldown > 0}
                  className={`flex h-full items-center gap-1 px-2 text-[11px] font-semibold leading-none transition disabled:cursor-not-allowed disabled:opacity-50 ${
                    isCustomSelection ? "rounded-l-[2px]" : "rounded-[2px]"
                  } ${
                    tradeFiltersDirty
                      ? "text-[#fae09e] hover:bg-[#382b15]"
                      : "text-[#ecd08b] hover:bg-[#292218]"
                  }`}
                >
                  <Search className="h-2.5 w-2.5 shrink-0" />
                  <span>
                    {tradeLoading
                      ? t.tradeSearching
                      : tradeCooldown > 0
                        ? `${t.tradeSearchBtn} (${tradeCooldown}${isUiRu ? "с" : "s"})`
                        : tradeFiltersDirty
                          ? isUiRu
                            ? "Обновить"
                            : "Update"
                          : t.tradeSearchBtn}
                  </span>
                </button>
                {tradeCooldown > 0 && (
                  <div className="pointer-events-none absolute bottom-full left-0 z-40 mb-1.5 w-max max-w-[260px] rounded-[4px] border border-[#3d3745] bg-[#141319] px-2.5 py-1.5 text-[11px] leading-snug text-[#d4cec3] opacity-0 shadow-[0_8px_24px_rgba(0,0,0,0.9)] transition-opacity duration-150 group-hover:opacity-100">
                    {isUiRu
                      ? "Пауза лимита PoE Trade, дождитесь таймера"
                      : "PoE Trade rate-limit pause, wait for timer"}
                  </div>
                )}
              </div>
              {isCustomSelection && (
                <div className="group relative flex">
                  <button
                    type="button"
                    onClick={() => setSelectedMods(defaultSelectedMods)}
                    aria-label={isUiRu ? "Сбросить галки" : "Reset filters"}
                    className={`flex h-full w-[22px] items-center justify-center rounded-r-[2px] border-l transition ${
                      tradeFiltersDirty
                        ? "border-[#87692c] text-[#e6c882] hover:bg-[#382b15] hover:text-[#fae09e]"
                        : "border-[#3d3322] text-[#b8a378] hover:bg-[#292218] hover:text-[#f0d084]"
                    }`}
                  >
                    <RotateCcw className="h-2.5 w-2.5" />
                  </button>
                  <div className="pointer-events-none absolute bottom-full left-0 z-40 mb-1.5 w-max max-w-[230px] rounded-[4px] border border-[#3d3745] bg-[#141319] px-2.5 py-1.5 text-[11px] leading-snug text-[#d4cec3] opacity-0 shadow-[0_8px_24px_rgba(0,0,0,0.9)] transition-opacity duration-150 group-hover:opacity-100">
                    {isUiRu
                      ? "Сбросить галки к рекомендуемым"
                      : "Reset checkboxes to recommended Trade filters"}
                  </div>
                </div>
              )}
            </div>
          )}
          {canAskAi && (
            <div className="group relative">
              <button
                type="button"
                onClick={() => void handleAskAi()}
                disabled={aiLoading}
                className={`flex h-[22px] items-center gap-1 rounded-[3px] border px-2 text-[11px] font-medium leading-none transition disabled:opacity-50 ${
                  suggestAi
                    ? "border-[#7a6030] bg-[#221b11] text-[#f0d084] hover:bg-[#2e2416]"
                    : "border-[#2e2b36] bg-[#16151c] text-[#c7c0b5] hover:border-[#474252] hover:bg-[#1e1d26] hover:text-[#f0eae0]"
                }`}
              >
                <Sparkles className={`h-2.5 w-2.5 shrink-0 ${aiLoading ? "animate-pulse" : ""}`} />
                <span>{aiLoading ? "..." : "AI"}</span>
              </button>
              <div className="pointer-events-none absolute bottom-full left-0 z-40 mb-1.5 w-max max-w-[230px] rounded-[4px] border border-[#3d3745] bg-[#141319] px-2.5 py-1.5 text-[11px] leading-snug text-[#d4cec3] opacity-0 shadow-[0_8px_24px_rgba(0,0,0,0.9)] transition-opacity duration-150 group-hover:opacity-100">
                {suggestAi
                  ? isUiRu
                    ? "Спорный предмет: стоит спросить AI"
                    : "Borderline item: worth asking AI"
                  : isUiRu
                    ? "Спросить второе мнение у AI"
                    : "Ask AI for a second opinion"}
              </div>
            </div>
          )}
          <button
            type="button"
            onClick={() => void api.openUrl(poe2db_url)}
            className="flex h-[22px] items-center gap-1 rounded-[3px] border border-[#2e2b36] bg-[#16151c] px-2 text-[11px] font-medium leading-none text-[#a8a196] transition hover:border-[#474252] hover:bg-[#1e1d26] hover:text-[#ece7dc]"
          >
            <span>{t.poe2dbBtn}</span>
            <ExternalLink className="h-2.5 w-2.5 shrink-0 opacity-75" />
          </button>
        </div>

        <span className="truncate text-[10.5px] tabular-nums text-[#6f6960]">
          {activeVerdict.from_ai
            ? aiOverride?.used_cloud &&
              aiOverride.remaining_today !== null &&
              aiOverride.daily_limit !== null
              ? `Cloud AI (${aiOverride.remaining_today}/${aiOverride.daily_limit})`
              : activeVerdict.model_used.split("/").pop()
            : t.badgeFree}{" "}
          · {displayLatency}ms
        </span>
      </div>
      <AutoHideBar
        running={timerRunning}
        visible={timerVisible}
        durationMs={timerDurationMs}
        resetKey={timerResetKey}
        colorClass={effStyle.bar}
      />
    </div>
  );
}

function RollFloatBar({
  pct,
  minLabel,
  maxLabel,
  tierBands,
  activeTier = null,
  itemIlvl = null,
  isAvgBounds = false,
  tooltipBelow = false,
  overroll = false,
  allowGold = true,
  customTooltip,
}: {
  pct: number;
  minLabel?: string;
  maxLabel?: string;
  tierBands?: {
    tier: number;
    start_pct: number;
    end_pct: number;
    lo: number;
    hi: number;
    ilvl: number;
  }[];
  activeTier?: number | null;
  itemIlvl?: number | null;
  isAvgBounds?: boolean;
  tooltipBelow?: boolean;
  overroll?: boolean;
  allowGold?: boolean;
  customTooltip?: string;
}) {
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const clamped = Math.max(0, Math.min(100, pct));
  const isTop = overroll || (allowGold && clamped >= 88);

  // Deduplicate visual notch positions so tight low tiers don't smear into a solid block
  const visualCuts: number[] = [];
  if (tierBands && tierBands.length > 1) {
    for (let i = 1; i < tierBands.length; i++) {
      const cut = tierBands[i].start_pct;
      if (cut >= 5 && cut <= 95) {
        if (visualCuts.length === 0 || cut - visualCuts[visualCuts.length - 1] >= 4) {
          visualCuts.push(cut);
        }
      }
    }
  }

  const hoveredBand =
    hoverIdx !== null && tierBands && tierBands[hoverIdx] ? tierBands[hoverIdx] : null;

  const handleBarMove = (e: React.MouseEvent<HTMLDivElement>) => {
    if (!tierBands || tierBands.length === 0) return;
    const rect = e.currentTarget.getBoundingClientRect();
    if (rect.width <= 0) return;
    const relPct = Math.max(0, Math.min(100, ((e.clientX - rect.left) / rect.width) * 100));
    let found = tierBands.findIndex((b) => relPct >= b.start_pct && relPct <= b.end_pct);
    if (found === -1) {
      found = relPct < tierBands[0].start_pct ? 0 : tierBands.length - 1;
    }
    if (found !== hoverIdx) setHoverIdx(found);
  };

  const fmtBandVal = (v: number) =>
    isAvgBounds
      ? String(Math.round(v))
      : Number.isInteger(v)
        ? String(v)
        : String(Math.round(v * 10) / 10);

  return (
    <div className="relative flex shrink-0 items-center gap-1 select-none">
      <span className="w-[22px] shrink-0 whitespace-nowrap text-right font-mono text-[10px] tabular-nums leading-none text-[#787168]">
        {minLabel ?? ""}
      </span>
      <div
        className="group relative flex h-4 w-[64px] shrink-0 cursor-default items-center"
        onMouseMove={handleBarMove}
        onMouseLeave={() => setHoverIdx(null)}
      >
        <div
          className="relative h-[5px] w-full overflow-hidden rounded-full opacity-95"
          style={{
            background:
              "linear-gradient(90deg, #8f363a 0%, #c46a35 26%, #c9a63e 52%, #3ca86b 77%, #32c2bd 91%, #7aeaff 100%)",
          }}
        >
          {hoveredBand && (
            <>
              {hoveredBand.start_pct > 0 && (
                <span
                  className="pointer-events-none absolute top-0 bottom-0 left-0 bg-[#0b0c10]/55"
                  style={{ width: `${hoveredBand.start_pct}%` }}
                />
              )}
              {hoveredBand.end_pct < 100 && (
                <span
                  className="pointer-events-none absolute top-0 bottom-0 right-0 bg-[#0b0c10]/55"
                  style={{ width: `${100 - hoveredBand.end_pct}%` }}
                />
              )}
              <span
                className="pointer-events-none absolute top-0 bottom-0 bg-white/25 shadow-[inset_0_0_0_1px_rgba(255,255,255,0.65)]"
                style={{
                  left: `${hoveredBand.start_pct}%`,
                  width: `${Math.max(4, hoveredBand.end_pct - hoveredBand.start_pct)}%`,
                }}
              />
            </>
          )}
          {visualCuts.map((cut, i) => (
            <span
              key={i}
              className="pointer-events-none absolute top-0 bottom-0 w-px bg-[#0c0d12]/80"
              style={{ left: `${cut}%` }}
            />
          ))}
        </div>
        <svg
          width="6"
          height="4"
          viewBox="0 0 6 4"
          className={`pointer-events-none absolute top-[0.5px] -translate-x-1/2 ${
            overroll
              ? "text-[#f8de8c] drop-shadow-[0_0_4px_rgba(242,204,108,0.95)]"
              : isTop
                ? "text-[#8cf2ff] drop-shadow-[0_0_3px_rgba(122,234,255,0.85)]"
                : "text-[#f2eee7]"
          }`}
          style={{ left: `${clamped}%` }}
          aria-hidden="true"
        >
          <path d="M0.5 0.5H5.5L3 3.5Z" fill="currentColor" />
        </svg>

        {hoveredBand && (
          <div
            className={`pointer-events-none absolute right-0 z-50 whitespace-nowrap rounded-[3px] border border-[#3c3644] bg-[#131217]/95 px-1.5 py-[2px] font-mono text-[10px] leading-tight shadow-[0_4px_12px_rgba(0,0,0,0.65)] ${
              tooltipBelow ? "top-full mt-1" : "bottom-full mb-1"
            }`}
          >
            <span
              className={
                activeTier !== null && hoveredBand.tier === activeTier
                  ? "font-bold text-[#f2cc6c]"
                  : "font-bold text-[#dcd5c9]"
              }
            >
              T{hoveredBand.tier}
            </span>
            <span className="mx-1 text-[#5c564e]">·</span>
            <span className="text-[#f0eae0]">
              {isAvgBounds ? "~" : ""}
              {hoveredBand.lo === hoveredBand.hi
                ? fmtBandVal(hoveredBand.lo)
                : `${fmtBandVal(hoveredBand.lo)}–${fmtBandVal(hoveredBand.hi)}`}
            </span>
            <span
              className={`ml-1.5 ${
                itemIlvl !== null && hoveredBand.ilvl > itemIlvl
                  ? "text-[#cc7c7c]"
                  : "text-[#8c857a]"
              }`}
            >
              ilvl {hoveredBand.ilvl}
            </span>
          </div>
        )}
        {!hoveredBand && customTooltip && (
          <div
            className={`pointer-events-none absolute right-0 z-50 whitespace-nowrap rounded-[3px] border border-[#3c3644] bg-[#131217]/95 px-1.5 py-[2px] text-[10px] leading-tight text-[#dcd5c9] opacity-0 shadow-[0_4px_12px_rgba(0,0,0,0.65)] transition-opacity duration-150 group-hover:opacity-100 ${
              tooltipBelow ? "top-full mt-1" : "bottom-full mb-1"
            }`}
          >
            {customTooltip}
          </div>
        )}
      </div>
      <span
        className={`w-[24px] shrink-0 whitespace-nowrap text-left font-mono text-[10px] tabular-nums leading-none ${
          overroll
            ? "font-bold text-[#f2cc6c]"
            : clamped >= 100 && allowGold
              ? "font-bold text-[#7aeaff]"
              : "text-[#b5afa5]"
        }`}
      >
        {maxLabel ?? ""}
      </span>
    </div>
  );
}

function CraftAdviceBlock({ advice, lang }: { advice: string; lang: Lang }) {
  const ru = lang === "ru";
  const lines = advice
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);
  const isStructured = lines.every((l) => /^[A-Z]\|/.test(l));

  if (!isStructured) {
    return (
      <div className="rounded-[3px] border-l-[3px] border-[#d4b06a] bg-[#1c1813] px-3 py-1.5 text-xs text-[#e3cb96]">
        {advice}
      </div>
    );
  }

  const tagMeta: Record<string, { label: string; cls: string }> = {
    P: {
      label: ru ? "Префикс" : "Prefix",
      cls: "bg-[#2a2216] text-[#f0d084] border-[#614e2c]",
    },
    S: {
      label: ru ? "Суффикс" : "Suffix",
      cls: "bg-[#182330] text-[#89b9e6] border-[#355270]",
    },
    Q: {
      label: ru ? "Качество" : "Quality",
      cls: "bg-[#14261c] text-[#78e0a1] border-[#2e6143]",
    },
    A: {
      label: ru ? "Помазание" : "Anoint",
      cls: "bg-[#251b2b] text-[#c79ce8] border-[#523966]",
    },
    R: {
      label: ru ? "Гнёзда" : "Runes",
      cls: "bg-[#222026] text-[#d4cec3] border-[#45414d]",
    },
    F: {
      label: "6/6",
      cls: "bg-[#261a1c] text-[#eb9b9b] border-[#5e383d]",
    },
  };

  return (
    <div className="rounded-[4px] border border-[#2d2720] bg-[#151311] px-2.5 py-1.5 space-y-1">
      <div className="text-[9.5px] font-bold uppercase tracking-wider text-[#9c8760]">
        {ru ? "Рекомендации" : "Next steps"}
      </div>
      {lines.map((line, i) => {
        const code = line[0];
        const text = line.slice(2);
        const meta = tagMeta[code] ?? {
          label: code,
          cls: "bg-[#242228] text-[#d4cec3] border-[#3d3945]",
        };
        return (
          <div key={i} className="flex items-center gap-2 text-xs leading-tight">
            <span
              className={`shrink-0 rounded-[2px] border px-1.5 py-[1px] font-mono text-[10px] font-bold ${meta.cls}`}
            >
              {meta.label}
            </span>
            <span className="truncate text-[#dcd5c9]">{text}</span>
          </div>
        );
      })}
    </div>
  );
}
