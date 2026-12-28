use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

const RU_UNIQUES_JSON: &str = include_str!("../../data/ru_uniques.json");
const RU_MARKET_ITEMS_JSON: &str = include_str!("../../data/ru_market_items.json");

fn ru_uniques_map() -> &'static HashMap<String, String> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| serde_json::from_str(RU_UNIQUES_JSON).unwrap_or_default())
}

fn ru_market_items_map() -> &'static HashMap<String, String> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| {
        let raw: HashMap<String, String> =
            serde_json::from_str(RU_MARKET_ITEMS_JSON).unwrap_or_default();
        let mut out = HashMap::with_capacity(raw.len() + 32);
        for (k, v) in raw {
            let folded = k.replace('ё', "е");
            if folded != k {
                out.entry(folded).or_insert_with(|| v.clone());
            }
            out.insert(k, v);
        }
        out
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameLocale {
    En,
    Ru,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemRarity {
    Normal,
    Magic,
    Rare,
    Unique,
    Currency,
    Gem,
    Quest,
    Unknown,
}

/// Declarative localization table for parsing PoE 2 clipboard text.
/// Adding a new client language only requires defining another `LocaleSpec`.
pub struct LocaleSpec {
    pub locale: GameLocale,
    pub item_class_prefix: &'static str,
    pub rarity_prefix: &'static str,
    pub item_level_prefix: &'static str,
    pub quality_prefix: &'static str,
    pub sockets_prefix: &'static str,
    pub stack_size_prefix: &'static str,
    pub spirit_prefix: &'static str,
    pub requirements_header: &'static str,
    pub req_level: &'static str,
    pub req_str: &'static str,
    pub req_dex: &'static str,
    pub req_int: &'static str,
    pub armour_prefix: &'static str,
    pub evasion_prefix: &'static str,
    pub energy_shield_prefix: &'static str,
    pub block_chance_prefix: &'static str,
    pub phys_damage_prefix: &'static str,
    pub elem_damage_prefix: &'static str,
    pub crit_chance_prefix: &'static str,
    pub aps_prefix: &'static str,
    pub corrupted_label: &'static str,
    pub mirrored_label: &'static str,
    pub unidentified_label: &'static str,
    pub split_label: &'static str,
    pub tag_implicit: &'static str,
    pub tag_enchant: &'static str,
    pub tag_rune: &'static str,
    pub tag_fractured: &'static str,
    pub tag_desecrated: &'static str,
    pub prefix_header_marker: &'static str,
    pub suffix_header_marker: &'static str,
    pub implicit_header_marker: &'static str,
    pub enchant_header_marker: &'static str,
    pub tier_marker: &'static str,
    pub note_prefix: &'static str,
    pub place_into_hint: &'static str,
}

pub const LOCALE_EN: LocaleSpec = LocaleSpec {
    locale: GameLocale::En,
    item_class_prefix: "Item Class:",
    rarity_prefix: "Rarity:",
    item_level_prefix: "Item Level:",
    quality_prefix: "Quality:",
    sockets_prefix: "Sockets:",
    stack_size_prefix: "Stack Size:",
    spirit_prefix: "Spirit:",
    requirements_header: "Requirements:",
    req_level: "Level:",
    req_str: "Str:",
    req_dex: "Dex:",
    req_int: "Int:",
    armour_prefix: "Armour:",
    evasion_prefix: "Evasion Rating:",
    energy_shield_prefix: "Energy Shield:",
    block_chance_prefix: "Block chance:",
    phys_damage_prefix: "Physical Damage:",
    elem_damage_prefix: "Elemental Damage:",
    crit_chance_prefix: "Critical Hit Chance:",
    aps_prefix: "Attacks per Second:",
    corrupted_label: "Corrupted",
    mirrored_label: "Mirrored",
    unidentified_label: "Unidentified",
    split_label: "Split",
    tag_implicit: "(implicit)",
    tag_enchant: "(enchant)",
    tag_rune: "(rune)",
    tag_fractured: "(fractured)",
    tag_desecrated: "(desecrated)",
    prefix_header_marker: "Prefix Modifier",
    suffix_header_marker: "Suffix Modifier",
    implicit_header_marker: "Implicit Modifier",
    enchant_header_marker: "Enchant Modifier",
    tier_marker: "Tier:",
    note_prefix: "Note:",
    place_into_hint: "Right click",
};

pub const LOCALE_RU: LocaleSpec = LocaleSpec {
    locale: GameLocale::Ru,
    item_class_prefix: "Класс предмета:",
    rarity_prefix: "Редкость:",
    item_level_prefix: "Уровень предмета:",
    quality_prefix: "Качество:",
    sockets_prefix: "Гнезда:",
    stack_size_prefix: "Размер стопки:",
    spirit_prefix: "Дух:",
    requirements_header: "Требования:",
    req_level: "Уровень:",
    req_str: "Сила:",
    req_dex: "Ловкость:",
    req_int: "Интеллект:",
    armour_prefix: "Броня:",
    evasion_prefix: "Уклонение:",
    energy_shield_prefix: "Энергетический щит:",
    block_chance_prefix: "Шанс блока:",
    phys_damage_prefix: "Физический урон:",
    elem_damage_prefix: "Урон от стихий:",
    crit_chance_prefix: "Шанс критического удара:",
    aps_prefix: "Атак в секунду:",
    corrupted_label: "Осквернено",
    mirrored_label: "Отражено",
    unidentified_label: "Неопознано",
    split_label: "Разделено",
    tag_implicit: "(собственное)",
    tag_enchant: "(зачарование)",
    tag_rune: "(руна)",
    tag_fractured: "(расколотый)",
    tag_desecrated: "(осквернённое)",
    prefix_header_marker: "Префикс",
    suffix_header_marker: "Суффикс",
    implicit_header_marker: "Собственное свойство",
    enchant_header_marker: "Зачарование",
    tier_marker: "Уровень:",
    note_prefix: "Примечание:",
    place_into_hint: "Нажмите правой кнопкой",
};

pub fn detect_locale(text: &str) -> Option<&'static LocaleSpec> {
    let first_lines: Vec<&str> = text.lines().take(5).collect();
    for line in &first_lines {
        let trimmed = line.trim();
        if trimmed.starts_with(LOCALE_RU.item_class_prefix)
            || trimmed.starts_with(LOCALE_RU.rarity_prefix)
        {
            return Some(&LOCALE_RU);
        }
        if trimmed.starts_with(LOCALE_EN.item_class_prefix)
            || trimmed.starts_with(LOCALE_EN.rarity_prefix)
        {
            return Some(&LOCALE_EN);
        }
    }
    None
}

pub fn parse_rarity(raw: &str) -> ItemRarity {
    match raw.trim().to_lowercase().as_str() {
        "normal" | "обычный" => ItemRarity::Normal,
        "magic" | "волшебный" => ItemRarity::Magic,
        "rare" | "редкий" => ItemRarity::Rare,
        "unique" | "уникальный" => ItemRarity::Unique,
        "currency" | "валюта" => ItemRarity::Currency,
        "gem" | "камень" => ItemRarity::Gem,
        "quest" | "квестовый" | "задание" => ItemRarity::Quest,
        _ => ItemRarity::Unknown,
    }
}

/// Maps common Russian PoE 2 currency/item names to canonical English names
/// used by poe.ninja / poe2scout market feeds.
pub fn ru_to_en_market_name(ru_name: &str) -> Option<&'static str> {
    match ru_name.trim() {
        // Core currency & PoE 2 Greater / Perfect tiers
        "Сфера возвышения" => Some("Exalted Orb"),
        "Большая сфера возвышения" => Some("Greater Exalted Orb"),
        "Совершенная сфера возвышения" => Some("Perfect Exalted Orb"),
        "Божественная сфера" => Some("Divine Orb"),
        "Сфера хаоса" => Some("Chaos Orb"),
        "Большая сфера хаоса" => Some("Greater Chaos Orb"),
        "Совершенная сфера хаоса" => Some("Perfect Chaos Orb"),
        "Сфера алхимии" => Some("Orb of Alchemy"),
        "Царская сфера" => Some("Regal Orb"),
        "Большая царская сфера" => Some("Greater Regal Orb"),
        "Совершенная царская сфера" => Some("Perfect Regal Orb"),
        "Сфера ваал" | "Сфера Ваал" => Some("Vaal Orb"),
        "Сфера удачи" => Some("Orb of Chance"),
        "Сфера отмены" => Some("Orb of Annulment"),
        "Сфера раскалывания" => Some("Fracturing Orb"),
        "Сфера усиления" => Some("Orb of Augmentation"),
        "Большая сфера усиления" => Some("Greater Orb of Augmentation"),
        "Совершенная сфера усиления" => Some("Perfect Orb of Augmentation"),
        "Сфера превращения" => Some("Orb of Transmutation"),
        "Большая сфера превращения" => Some("Greater Orb of Transmutation"),
        "Совершенная сфера превращения" => Some("Perfect Orb of Transmutation"),
        "Зеркало Каландры" => Some("Mirror of Kalandra"),
        "Замок Хинекоры" => Some("Hinekora's Lock"),
        "Призма камнереза" => Some("Gemcutter's Prism"),
        "Сфера ювелира (малая)" | "Малая сфера ювелира" => Some("Lesser Jeweller's Orb"),
        "Сфера ювелира (большая)" | "Большая сфера ювелира" => Some("Greater Jeweller's Orb"),
        "Сфера ювелира (совершенная)" | "Совершенная сфера ювелира" => {
            Some("Perfect Jeweller's Orb")
        }
        "Сфера ремесленника" => Some("Artificer's Orb"),
        "Осколок ремесленника" => Some("Artificer's Shard"),
        "Осколок удачи" => Some("Chance Shard"),
        "Точильный камень" => Some("Blacksmith's Whetstone"),
        "Деталь доспеха" => Some("Armourer's Scrap"),
        "Стеклянная масса" => Some("Glassblower's Bauble"),
        "Сфера чародея" => Some("Arcanist's Etcher"),
        "Сфера искажения" => Some("Orb of Scouring"),
        // High-value Ritual Omens & Simulacrum
        "Симулякр" => Some("Simulacrum"),
        "Предзнаменование света" => Some("Omen of Light"),
        "Предзнаменование удачи" => Some("Omen of Chance"),
        "Предзнаменование обтёсывания" | "Предзнаменование обтесывания" => Some("Omen of Whittling"),
        "Предзнаменование улучшения" => Some("Omen of Amelioration"),
        "Предзнаменование освящения" => Some("Omen of Sanctification"),
        "Предзнаменование благословенных" => Some("Omen of the Blessed"),
        // Trial keys & special currency
        "Начертанный Ультиматум" | "Начертанный ультиматум" => Some("Inscribed Ultimatum"),
        "Бария джинна" | "Джинн барья" => Some("Djinn Barya"),
        // Popular uniques & bases (for instant market & poe2db slug lookup)
        "Изобретательность" => Some("Ingenuity"),
        "Астраментис" => Some("Astramentis"),
        "Охотник за головами" => Some("Headhunter"),
        "Фрагменты сновидений" => Some("Dream Fragments"),
        "Временной разлом" => Some("Temporalis"),
        "Шёпот братства" | "Шепот братства" => Some("Whisper of the Brotherhood"),
        "Звёздный амулет" | "Звездный амулет" => Some("Stellar Amulet"),
        "Амулет с янтарём" | "Амулет с янтарем" | "Янтарный амулет" => Some("Amber Amulet"),
        "Амулет с нефритом" | "Нефритовый амулет" => Some("Jade Amulet"),
        "Амулет с лазуритом" => Some("Lapis Amulet"),
        "Лазурный амулет" => Some("Azure Amulet"),
        "Тяжёлый ремень" | "Тяжелый ремень" | "Тяжёлый пояс" | "Тяжелый пояс" => {
            Some("Heavy Belt")
        }
        "Практичный ремень" | "Пояс-утилита" | "Пояс изобретателя" => Some("Utility Belt"),
        "Кольцо с сапфиром" | "Сапфировое кольцо" => Some("Sapphire Ring"),
        "Кольцо с рубином" | "Рубиновое кольцо" => Some("Ruby Ring"),
        "Кольцо с топазом" | "Топазовое кольцо" => Some("Topaz Ring"),
        "Кольцо с аметистом" | "Аметистовое кольцо" => Some("Amethyst Ring"),
        "Радужное кольцо" | "Призматическое кольцо" => Some("Prismatic Ring"),
        "Кольцо Разлома" | "Кольцо разлома" => Some("Breach Ring"),
        "Сумеречное кольцо" => Some("Dusk Ring"),
        "Мглистое кольцо" => Some("Gloam Ring"),
        "Кольцо полутени" => Some("Penumbra Ring"),
        "Тусклое кольцо" => Some("Tenebrous Ring"),
        "Сумеречный амулет" => Some("Dusk Amulet"),
        "Мглистый амулет" => Some("Gloam Amulet"),
        "Амулет полутени" => Some("Penumbra Amulet"),
        "Тусклый амулет" => Some("Tenebrous Amulet"),
        _ => None,
    }
}

/// Maps Russian PoE 2 Unique and Rune names to canonical English names
/// used by poe.ninja / poe2scout market feeds.
pub fn ru_to_en_dynamic_market_name(ru_name: &str) -> Option<String> {
    if let Some(exact) = ru_to_en_market_name(ru_name) {
        return Some(exact.to_string());
    }
    let low = ru_name.trim().to_lowercase();
    if let Some(en_item) = ru_market_items_map()
        .get(&low)
        .or_else(|| ru_uniques_map().get(&low))
    {
        return Some(en_item.clone());
    }
    let no_yo = low.replace('ё', "е");
    if no_yo != low {
        if let Some(en_item) = ru_market_items_map()
            .get(&no_yo)
            .or_else(|| ru_uniques_map().get(&no_yo))
        {
            return Some(en_item.clone());
        }
    }
    let (tier_prefix, rest) = if let Some(r) = low.strip_prefix("малая руна ") {
        ("Lesser ", r)
    } else if let Some(r) = low.strip_prefix("большая руна ") {
        ("Greater ", r)
    } else if let Some(r) = low.strip_prefix("совершенная руна ") {
        ("Perfect ", r)
    } else {
        ("", low.strip_prefix("руна ")?)
    };

    let rune_en = match rest.trim() {
        "тела" => "Body",
        "железа" => "Iron",
        "разума" => "Mind",
        "пустыни" => "Desert",
        "ледника" => "Glacial",
        "бури" => "Storm",
        "вдохновения" => "Inspiration",
        "камня" => "Stone",
        "зрения" => "Vision",
        "возрождения" => "Rebirth",
        "решимости" => "Resolve",
        "крепости" | "стойкости" => "Robust",
        "заряда" => "Charging",
        "адепта" | "искусности" => "Adept",
        "барьера" | "защиты" => "Ward",
        _ => return None,
    };

    Some(format!("{tier_prefix}{rune_en} Rune"))
}

/// Maps Russian or English PoE 2 item classes to valid poe2db.tw category slugs.
pub fn item_class_to_poe2db_slug(item_class: &str) -> Option<&'static str> {
    let low = item_class.trim().to_lowercase();
    if low.contains("amulet") || low.contains("амулет") {
        Some("Amulets")
    } else if low.contains("ring") || low.contains("кольц") {
        Some("Rings")
    } else if low.contains("belt") || low.contains("пояс") {
        Some("Belts")
    } else if low.contains("crossbow") || low.contains("арбалет") || low.contains("самострел") {
        Some("Crossbows")
    } else if low.contains("bow") || low.contains("лук") {
        Some("Bows")
    } else if low.contains("quartersta") || low.contains("боевые посох") || low.contains("боевой посох") {
        Some("Quarterstaves")
    } else if low.contains("stave") || low.contains("staff") || low.contains("посох") {
        Some("Staves")
    } else if low.contains("wand") || low.contains("жезл") {
        Some("Wands")
    } else if low.contains("sceptre") || low.contains("скипетр") {
        Some("Sceptres")
    } else if low.contains("two hand") && (low.contains("mace") || low.contains("булав"))
        || low.contains("двуручн") && low.contains("булав")
    {
        Some("Two_Hand_Maces")
    } else if low.contains("mace") || low.contains("булав") {
        Some("One_Hand_Maces")
    } else if low.contains("two hand") && (low.contains("sword") || low.contains("меч"))
        || low.contains("двуручн") && low.contains("меч")
    {
        Some("Two_Hand_Swords")
    } else if low.contains("sword") || low.contains("меч") {
        Some("One_Hand_Swords")
    } else if low.contains("two hand") && (low.contains("axe") || low.contains("топор"))
        || low.contains("двуручн") && low.contains("топор")
    {
        Some("Two_Hand_Axes")
    } else if low.contains("axe") || low.contains("топор") {
        Some("One_Hand_Axes")
    } else if low.contains("claw") || low.contains("когт") {
        Some("Claws")
    } else if low.contains("dagger") || low.contains("кинжал") {
        Some("Daggers")
    } else if low.contains("trap") || low.contains("ловушк") {
        Some("Traps")
    } else if low.contains("buckler") || low.contains("баклер") || low.contains("targe") || low.contains("тарджет") {
        Some("Bucklers")
    } else if low.contains("relic") || low.contains("реликв") {
        Some("Relics")
    } else if low.contains("omen") || low.contains("предзнаменован") {
        Some("Omen")
    } else if low.contains("socketable") || low.contains("augment") || low.contains("усилител") {
        Some("Runes")
    } else if low.contains("boot") || low.contains("сапог") || low.contains("ботин") {
        Some("Boots")
    } else if low.contains("glove") || low.contains("перчат") {
        Some("Gloves")
    } else if low.contains("helmet") || low.contains("шлем") {
        Some("Helmets")
    } else if low.contains("body armour") || low.contains("нагрудн") || low.contains("доспех") {
        Some("Body_Armours")
    } else if low.contains("shield") || low.contains("щит") {
        Some("Shields")
    } else if low.contains("foci") || low.contains("focus") || low.contains("фокус") {
        Some("Foci")
    } else if low.contains("quiver") || low.contains("колчан") {
        Some("Quivers")
    } else if low.contains("waystone") || low.contains("путев") {
        Some("Waystones")
    } else if low.contains("jewel") || low.contains("самоцвет") {
        Some("Jewels")
    } else if low.contains("ultimatum") || low.contains("ультиматум") {
        Some("Inscribed_Ultimatum")
    } else if low.contains("barya") || low.contains("бари") {
        Some("Djinn_Barya")
    } else if low.contains("talisman") || low.contains("талисман") {
        Some("Talismans")
    } else if low.contains("spear") || low.contains("копь") {
        Some("Spears")
    } else if low.contains("flail") || low.contains("цеп") {
        Some("Flails")
    } else if low.contains("charm") || low.contains("оберег") {
        Some("Charms")
    } else if low.contains("flask") || low.contains("флакон") {
        Some("Flasks")
    } else if low.contains("tablet") || low.contains("скрижал") || low.contains("плитк") {
        Some("Precursor_Tablet")
    } else if low.contains("currency") || low.contains("валют") {
        Some("Currency")
    } else {
        None
    }
}
