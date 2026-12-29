use super::*;
use crate::parser::parse_item;

#[test]
fn scores_strong_ru_amulet_with_breakdown() {
    let raw = "\
Класс предмета: Амулеты
Редкость: Редкий
Символ бури
Звёздный амулет
--------
Дух: 48
--------
Уровень предмета: 80
--------
+18 ко всем характеристикам (собственное)
--------
+82 к максимуму здоровья
+34% к сопротивлению молнии
+28% к сопротивлению огню
+2 к уровню всех умений чар";
    let item = parse_item(raw).unwrap();
    let report = score_rare_item(&item);
    assert!(report.score >= 85, "expected S-tier score, got {}", report.score);
    assert_eq!(report.grade, "S");
    assert_eq!(report.suggested_action, "sell");
    assert!(report.breakdown.len() >= 5);
    assert!(report.breakdown.iter().any(|f| f.quality == RollQuality::Top && f.points >= 25));
}

#[test]
fn scores_trash_boots_as_grade_d_with_penalty() {
    let raw = "\
Item Class: Boots
Rarity: Rare
Rotting Treads
Wrapped Sandals
--------
Item Level: 54
--------
+12 to Accuracy Rating
Regenerate 3 Life per second
+14% to Cold Resistance";
    let item = parse_item(raw).unwrap();
    let report = score_rare_item(&item);
    assert!(report.score < 20, "expected D-grade score, got {}", report.score);
    assert_eq!(report.grade, "D");
    assert_eq!(report.suggested_action, "trash");
    assert!(report.breakdown.iter().any(|f| f.quality == RollQuality::Penalty && f.points < 0));
}

#[test]
fn scores_dangerous_waystone_low_with_penalties() {
    let raw = "\
Item Class: Waystones
Rarity: Rare
Doom Corridor
Waystone (Tier 15)
--------
Item Level: 80
--------
-12% maximum Player Resistances
Monsters deal 28% extra Damage as Chaos
Monsters penetrate 15% Elemental Resistances
+180% Waystone Drop Chance";
    let item = parse_item(raw).unwrap();
    let report = score_rare_item(&item);
    assert!(report.score < 35, "expected low score for rippy waystone, got {}", report.score);
    assert_eq!(report.suggested_action, "trash");
    assert!(report.breakdown.iter().filter(|f| f.quality == RollQuality::Penalty).count() >= 3);
}

#[test]
fn scores_ru_advanced_t1_t2_quiver_high() {
    let raw = "\
Класс предмета: Колчаны
Редкость: Редкий
Гипнотический полет
Колчан двуглавых стрел
--------
Требуется: Уровень 48
--------
Уровень предмета: 81
--------
{ Собственное свойство — Атака }
29(20-30)% повышение глобальной меткости
--------
{ Префикс \"Шоковый\" (Уровень: 2) — Урон, Стихийный, Молния, Атака }
Добавляет от 2(1-2) до 45(41-47) урона от молнии к атакам
{ Префикс \"Ледяной\" (Уровень: 2) — Урон, Стихийный, Холод, Атака }
Добавляет от 14(14-15) до 24(22-24) урона от холода к атакам
{ Префикс \"Раздирающий\" (Уровень: 2) — Урон }
38(36-40)% увеличение урона умениями лука
{ Суффикс \"вытягивания\" (Уровень: 1) — Мана }
Дарует 21(21-27) маны за каждого убитого врага
{ Суффикс \"доблести\" (Уровень: 1) — Здоровье }
Дарует 51(41-53) здоровья за каждого убитого врага
{ Суффикс \"знаменитости\" (Уровень: 1) — Атака, Скорость }
14(14-16)% повышение скорости атаки
--------
Можно использовать только с луком в руках.";
    let item = parse_item(raw).expect("valid RU quiver");
    assert_eq!(item.requirements.level, Some(48));
    assert_eq!(item.open_prefixes, Some(0));
    assert_eq!(item.open_suffixes, Some(0));
    assert_eq!(item.mods.iter().filter(|m| m.kind == ModKind::Explicit).count(), 6);
    let report = score_rare_item(&item);
    assert!(
        (75..=82).contains(&report.score),
        "expected Rank A score (75..=82) for T1/T2 quiver without +Projectile Skills, got {} (breakdown: {:?})",
        report.score,
        report.breakdown
    );
    assert_eq!(report.grade, "A");
    assert_eq!(report.suggested_action, "sell");
}

#[test]
fn scores_act3_leveling_boots_fairly_for_beginners() {
    let raw = "\
Item Class: Boots
Rarity: Rare
Wind Stride
Velvet Slippers
--------
Item Level: 32
--------
15% increased Movement Speed
+42 to maximum Life
+18% to Fire Resistance
+16% to Cold Resistance";
    let item = parse_item(raw).expect("valid leveling boots");
    let report = score_rare_item(&item);
    assert!(
        report.score >= 60 && report.grade == "B",
        "expected strong Grade B leveling score for Act 3 boots, got {} ({})",
        report.score,
        report.grade
    );
    assert_eq!(report.suggested_action, "keep");
}

#[test]
fn suggests_20pct_quality_boost_on_zero_quality_phys_weapon() {
    let raw = "\
Item Class: Bows
Rarity: Rare
Sharp Song
Dualstring Bow
--------
Physical Damage: 200-320
Attacks per Second: 1.50
--------
Item Level: 80
--------
110% increased Physical Damage
18% increased Attack Speed
+25% to Critical Damage Bonus";
    let item = parse_item(raw).expect("valid bow");
    let report = score_rare_item(&item);
    let craft = report.craft_en.expect("should suggest +20% quality on usable phys bow");
    assert!(craft.contains("+20% Quality"), "unexpected craft hint: {craft}");

    let trash_raw = "\
Item Class: Bows
Rarity: Rare
Dull Twig
Shortbow
--------
Physical Damage: 100-150
Attacks per Second: 1.40
--------
Item Level: 67
--------
30% increased Physical Damage";
    let trash = parse_item(trash_raw).expect("valid trash bow");
    let trash_report = score_rare_item(&trash);
    assert!(trash_report.craft_en.is_none(), "TRASH weapons must not suggest Whetstones");
}

#[test]
fn suggests_anoint_and_specific_affix_target_for_amulet() {
    let raw = "\
Класс предмета: Амулеты
Редкость: Редкий
Символ бури
Звёздный амулет
--------
Уровень предмета: 80
--------
{ Префикс \"Здоровый\" (Уровень: 2) — Здоровье }
+82 к максимуму здоровья
{ Суффикс \"Грозы\" (Уровень: 2) — Молния }
+34% к сопротивлению молнии
{ Суффикс \"Пламени\" (Уровень: 2) — Огонь }
+30% к сопротивлению огню";
    let item = parse_item(raw).expect("valid amulet");
    let report = score_rare_item(&item);
    let craft_ru = report.craft_ru.expect("should give slot-specific craft advice");
    assert!(craft_ru.contains("Дух"), "expected Spirit prefix tip: {craft_ru}");
    assert!(craft_ru.contains("+Уровни"), "expected +Levels suffix tip: {craft_ru}");
    assert!(!craft_ru.contains("Дист. эмоции"), "should not emit noisy anoint reminder: {craft_ru}");
}

#[test]
fn scores_good_rare_jewel_high() {
    let raw = "\
Класс предмета: Самоцветы
Редкость: Редкий
Сияние бури
Сапфир
--------
Уровень предмета: 79
--------
15% увеличение урона от молнии
14% повышение шанса критического удара
16% увеличение максимума энергетического щита
14% повышение регенерации маны";
    let item = parse_item(raw).expect("valid RU jewel");
    let report = score_rare_item(&item);
    assert!(
        report.score >= 55,
        "expected strong score for 4-mod jewel, got {} ({:?})",
        report.score,
        report.breakdown
    );
}

#[test]
fn scores_utility_life_flask_fairly() {
    let raw = "\
Item Class: Life Flasks
Rarity: Magic
Bubbling Ultimate Life Flask of Refilling
--------
Item Level: 75
--------
50% of Recovery applied Instantly
Gains 0.25 Charges per Second";
    let item = parse_item(raw).expect("valid life flask");
    let report = score_rare_item(&item);
    assert!(
        report.score >= 65,
        "expected strong flask score, got {}",
        report.score
    );
    assert_eq!(report.suggested_action, "keep");
}

#[test]
fn does_not_recommend_crafting_low_dps_ilvl66_quarterstaff_or_suggest_caster_mods() {
    let raw = "\
Класс предмета: Боевые посохи
Редкость: Редкий
Черепной столп
Извечный боевой посох
--------
Физический урон: 71-118 (augmented)
Урон от молнии: 8-120 (lightning)
Шанс крит. попадания: 11.90% (augmented)
Атак в секунду: 1.30
--------
Требуется: Уровень 61, 84 Ловк, 34 Инт
--------
Уровень предмета: 66
--------
{ Собственное свойство — Чародейский, Проклятие }
Вы можете наложить дополнительное проклятие
--------
{ Префикс \"Убийственный\" (Уровень: 4) — Урон, Физический, Атака }
Добавляет от 22(17-27) до 36(30-45) физического урона
{ Префикс \"Шоковый\" (Уровень: 4) — Урон, Стихийный, Молния, Атака }
Добавляет от 8(1-8) до 120(117-149) урона от молнии
{ Суффикс \"погрома\" (Уровень: 5) — Атака, Критический }
19(17-26)% повышение шанса критического удара
{ Суффикс \"прилипалы\" (Уровень: 3) — Здоровье, Физический, Атака }
7.12(7-7.9)% физического урона от атак похищается в виде здоровья";
    let item = parse_item(raw).expect("valid RU quarterstaff");
    let report = score_rare_item(&item);
    assert_ne!(
        report.suggested_action, "craft",
        "should not tell player to spend Exalts on 206 tDPS ilvl 66 2H: {:?}",
        report
    );
    assert!(report.score < 48, "expected low score (<48), got {}", report.score);
    if let Some(c) = &report.craft_ru {
        assert!(!c.contains("Урон чар"), "quarterstaff must never suggest caster mods: {c}");
    }
}

#[test]
fn parses_ru_socketed_rune_gloves_without_dropping_explicit_mods() {
    let raw = "\
Класс предмета: Перчатки
Редкость: Редкий
Неистовый хват
Руннокованые закалённые рукавицы
--------
Броня: 49
Рунический барьер: 17
--------
Требуется: Уровень 30, 22 Сила
--------
Гнезда: S 
--------
Уровень предмета: 38
--------
+14% к сопротивлению огню (rune)
--------
{ Префикс \"Аквамариновый\" (Уровень: 4) — Мана }
+78(65-79) к максимуму маны
{ Префикс \"Пульсирующий\" (Уровень: 6) — Урон, Стихийный, Молния, Атака }
Добавляет от 1 до 24(23-27) урона от молнии к атакам
{ Префикс \"Дымящийся\" (Уровень: 7) — Урон, Стихийный, Огонь, Атака }
Добавляет от 8(6-8) до 11(10-13) урона от огня к атакам
{ Суффикс \"грозовой тучи\" (Уровень: 5) — Стихийный, Молния, Сопротивление }
+22(21-25)% к сопротивлению молнии
{ Суффикс \"мастерства\" (Уровень: 2) — Атака, Скорость }
12(11-13)% повышение скорости атаки
{ Суффикс \"подкладки\" (Уровень: 3) — Броня, Стихийный }
+29(26-31)% брони также применяется к получаемому урону от стихий";
    let item = parse_item(raw).expect("valid RU rune-socketed gloves");
    assert_eq!(item.requirements.level, Some(30));
    assert_eq!(item.requirements.strength, Some(22));
    assert_eq!(item.mods.iter().filter(|m| m.kind == ModKind::Rune).count(), 1);
    assert_eq!(item.mods.iter().filter(|m| m.kind == ModKind::Explicit).count(), 6);
    let report = score_rare_item(&item);
    assert!(
        report.score >= 60 && report.grade == "B",
        "expected strong Grade B leveling score for 6-mod ilvl 38 gloves, got {} ({:?})",
        report.score,
        report.breakdown
    );
    assert_eq!(report.suggested_action, "keep");
    assert!(
        report.key_mods.iter().any(|m| m.contains("скорости атаки")),
        "12% T2 Attack Speed on gloves must be auto-selected in top key_mods: {:?}",
        report.key_mods
    );
}

#[test]
fn scores_high_evasion_hybrid_life_helm_as_grade_a_without_exalt_warning() {
    let raw = "\
Класс предмета: Шлемы
Редкость: Редкий
Вампирский свод
Тканая шляпа
--------
Качество: +20% (augmented)
Уклонение: 638 (augmented)
--------
Требуется: Уровень 65, 91 Ловк
--------
Гнезда: S 
--------
Уровень предмета: 76
--------
+18% к сопротивлению огню (rune)
--------
{ Префикс \"Юркий\" (Уровень: 4) — Уклонение }
+107(88-116) к уклонению
{ Префикс \"Бараний\" (Уровень: 3) — Здоровье, Уклонение }
32(27-32)% увеличение уклонения
+31(26-32) к максимуму здоровья
{ Префикс \"Сильный\" (Уровень: 6) — Здоровье }
+68(60-79) к максимуму здоровья
{ Суффикс \"магмы\" (Уровень: 2) — Стихийный, Огонь, Сопротивление }
+36(36-40)% к сопротивлению огню
{ Суффикс \"молнии\" (Уровень: 2) — Стихийный, Молния, Сопротивление }
+39(36-40)% к сопротивлению молнии
{ Суффикс \"сокола\" (Уровень: 5) — Характеристика }
+18(17-20) к ловкости";
    let item = parse_item(raw).expect("valid RU high-evasion helm");
    let report = score_rare_item(&item);
    assert!(
        (58..=66).contains(&report.score),
        "expected Rank B (58..=66) for 638 EV + 99 Life + 75% Res helm without chase suffix (1 ex on Trade), got {} ({:?})",
        report.score,
        report.breakdown
    );
    assert!(report.breakdown.iter().any(|f| f.label.contains("Evasion 638") && f.points >= 10));
    assert!(!report.summary_ru.contains("Тратить Экзальты невыгодно"));
}

#[test]
fn parses_grants_skill_weapon_without_dropping_explicit_mods_or_negative_zero() {
    let raw = "\
Класс предмета: Ловушки
Редкость: Редкий
Чумной прибор
Розеточная ловушка
--------
Качество: +7% (augmented)
Физический урон: 56-90 (augmented)
Шанс крит. попадания: 12.00%
Атак в секунду: 1.70
--------
Требуется: Уровень 54, 53 Ловк, 53 (unmet) Инт
--------
Уровень предмета: 56
--------
Дарует умение: Ловушка со шрапнелью
--------
{ Префикс \"Болезненный\" (Уровень: 8) — Урон, Физический, Атака }
Добавляет от 6(5-8) до 9(9-14) физического урона
{ Префикс \"Гладиаторский\" (Уровень: 6) — Урон, Физический, Атака }
30(25-34)% увеличение физического урона
+51(47-72) к меткости
{ Суффикс \"триумфа\" (Уровень: 6) — Здоровье }
Дарует 13(10-18) здоровья за каждого убитого врага
{ Суффикс \"иссушенного\" (Уровень: 4) — Мана, Физический, Атака }
5.08(5-5.9)% физического урона от атак похищается в виде маны";
    let item = parse_item(raw).expect("valid RU trap with Grants Skill");
    assert_eq!(item.mods.iter().filter(|m| m.kind == ModKind::Explicit).count(), 5);
    assert!(!item.mods.iter().any(|m| m.text.contains("Дарует умение")));
    let report = score_rare_item(&item);
    assert!(!report.breakdown.iter().any(|f| f.label.contains("-0 elem")));
}

#[test]
fn scores_belt_with_2_charm_slots_and_chaos_res_fairly() {
    let raw = "\
Класс предмета: Пояса
Редкость: Редкий
Драконье сплетение
Длинный ремень
--------
Требуется: Уровень 30
--------
Уровень предмета: 71
--------
{ Собственное свойство — Оберег }
20(15-20)% увеличение длительности эффекта оберега
{ Собственное свойство — Оберег }
Имеет 2(1-2) ячейки для оберегов
--------
{ Префикс \"Мощный\" (Уровень: 5) — Здоровье }
+96(80-99) к максимуму здоровья
{ Суффикс \"лишённого\" (Уровень: 5) — Хаос, Сопротивление }
+8(8-11)% к сопротивлению хаосу
{ Суффикс \"йети\" (Уровень: 5) — Стихийный, Холод, Сопротивление }
+24(21-25)% к сопротивлению холоду
{ Суффикс \"умеренности\" (Уровень: 4) — Оберег }
16(16-14)% уменьшение количества используемых зарядов оберегов";
    let item = parse_item(raw).expect("valid RU 2-charm belt");
    let report = score_rare_item(&item);
    assert!(
        report.score >= 35 && report.score < 50,
        "expected modest Grade C score for 2-charm-slot + 96 Life + Cold/Chaos res belt, got {} ({:?})",
        report.score,
        report.breakdown
    );
    assert_ne!(
        report.suggested_action, "craft",
        "Grade C belt with only 1 strong explicit should not suggest crafting"
    );
    assert!(report.breakdown.iter().any(|f| f.label.contains("2 ячейки") && f.points == 6));
    assert!(report.breakdown.iter().any(|f| f.label.contains("хаосу") && f.points >= 5));
}

#[test]
fn scores_endgame_caster_wand_with_grants_skill_and_extra_damage_as_s_tier() {
    let raw = "\
Класс предмета: Жезлы
Редкость: Редкий
Шёпот бури
Настроенный жезл
--------
Требуется: Уровень 72, 151 Инт
--------
Уровень предмета: 81
--------
Дарует умение: Искра (уровень 18)
--------
{ Префикс \"Рунический\" (Уровень: 2) — Урон, Чары }
78(70-84)% увеличение урона от чар
{ Префикс \"Штормовой\" (Уровень: 1) — Молния }
Наносит 25(21-27)% урона в виде дополнительного урона от молнии
{ Префикс \"Лазурный\" (Уровень: 2) — Мана }
+132(120-139) к максимуму маны
{ Суффикс \"громовержца\" (Уровень: 1) — Молния, Камень }
+4 к уровню всех умений молнии
{ Суффикс \"проворства\" (Уровень: 2) — Чары, Скорость }
24(21-25)% повышение скорости сотворения чар";
    let item = parse_item(raw).expect("valid RU caster wand");
    assert_eq!(item.mods.iter().filter(|m| m.kind == ModKind::Explicit).count(), 5);
    let report = score_rare_item(&item);
    assert!(
        report.score >= 85,
        "expected S-tier score for +4 caster wand, got {} ({:?})",
        report.score,
        report.breakdown
    );
    assert_eq!(report.grade, "S");
}

#[test]
fn scores_minion_spirit_sceptre_high() {
    let raw = "\
Класс предмета: Скипетры
Редкость: Редкий
Знак повелителя
Гремучий скипетр
--------
Дух: 145 (augmented)
--------
Уровень предмета: 80
--------
Дарует умение: Скелет-воин (уровень 18)
--------
48% увеличение духа
+3 к уровню всех умений приспешников
Приспешники имеют 52% увеличение урона";
    let item = parse_item(raw).expect("valid RU minion sceptre");
    let report = score_rare_item(&item);
    assert!(
        report.score >= 70,
        "expected A/S-tier score for 3-mod minion spirit sceptre without double-counting spirit, got {} ({:?})",
        report.score,
        report.breakdown
    );
    assert!(matches!(report.grade.as_str(), "A" | "S"));
}

#[test]
fn does_not_overprice_low_spirit_aura_sceptre_without_minion_skills() {
    // Real user anomaly (Dusk Star): 125 Spirit, no +Minion Skills, Trade median 1 ex (3343 lots)
    let raw = "\
Item Class: Sceptres
Rarity: Rare
Dusk Star
Stoic Sceptre
--------
Quality: +6% (augmented)
Spirit: 125 (augmented)
--------
Item Level: 77
--------
Allies in your Presence deal 40% increased Damage (rune)
--------
Grants Skill: Level 17 Discipline
--------
{ Prefix Modifier \"Provocative\" (Tier: 5) — Damage }
Allies in your Presence deal 62(55-64)% increased Damage
{ Prefix Modifier \"Lord's\" (Tier: 8) }
25(20-26)% increased Spirit
{ Suffix Modifier \"of Direction\" (Tier: 4) — Aura }
37(36-45)% increased Presence Area of Effect
{ Suffix Modifier \"of Expertise\" (Tier: 2) — Caster, Speed }
Allies in your Presence have 14(13-16)% increased Cast Speed
{ Suffix Modifier \"of Evolution\" (Tier: 3) — Elemental, Fire, Cold, Lightning, Resistance }
Allies in your Presence have +13(12-14)% to all Elemental Resistances";
    let item = parse_item(raw).expect("valid EN sceptre");
    let report = score_rare_item(&item);
    assert!(
        report.score <= 45,
        "1-exalt 125-spirit sceptre without +Minion Skills must not score high, got {} ({:?})",
        report.score,
        report.breakdown
    );
}

#[test]
fn parses_tiered_unidentified_item_and_maps_ru_crossbows_targes_tablets() {
    let unid_raw = "\
Item Class: One Hand Swords
Rarity: Rare
Falchion
--------
Physical Damage: 40-67
Critical Hit Chance: 5.00%
Attacks per Second: 1.40
--------
Item Level: 65
--------
Unidentified (Tier 2)";
    let unid = parse_item(unid_raw).expect("valid tiered unidentified sword");
    assert!(unid.unidentified, "Unidentified (Tier 2) must set unidentified=true");
    assert!(unid.mods.is_empty(), "Unidentified (Tier 2) must not be parsed as an explicit mod");

    assert_eq!(
        crate::market::trade_api::item_class_to_trade2_category("Самострелы"),
        Some("weapon.crossbow")
    );
    assert_eq!(
        crate::parser::poe2db::item_class_to_slot("Самострелы"),
        Some("crossbow")
    );
    assert_eq!(
        crate::market::trade_api::item_class_to_trade2_category("Тарджеты"),
        Some("armour.targe")
    );
    assert_eq!(
        crate::market::trade_api::item_class_to_trade2_category("Плитки"),
        Some("map.tablet")
    );
    assert_eq!(
        crate::market::trade_api::item_class_to_trade2_category("Валюта"),
        Some("currency")
    );
    assert_eq!(
        crate::market::trade_api::item_class_to_trade2_category("Augment"),
        Some("currency.socketable")
    );
}

#[test]
fn scores_ru_wed_bow_extra_arrow_hybrid_armour_and_low_tier_waystone() {
    // 1. RU Bow with extra arrow suffix and crafted/desecrated headers
    let bow_raw = "\
Класс предмета: Луки
Редкость: Редкий
Чумной гром
Племенной лук
--------
Физический урон: 37-55
Урон от холода: 43-63 (cold)
Шанс крит. попадания: 5.00%
Атак в секунду: 1.31 (augmented)
--------
Уровень предмета: 66
--------
{ Суффикс \"охотника\" (Уровень: 3) }
+2 к уровню всех камней умений снарядов
{ Суффикс \"осколков\" (Уровень: 2) — Атака }
Атаки луком с +149(125-150)% превосходящим шансом могут выпустить дополнительный снаряд";
    let bow = parse_item(bow_raw).expect("valid RU bow");
    let bow_rep = score_rare_item(&bow);
    let arrow = bow_rep
        .breakdown
        .iter()
        .find(|f| f.label.contains("дополнительный снаряд"))
        .expect("extra arrow factor present");
    assert!(arrow.points >= 18, "extra arrow must score Top, got {}", arrow.points);

    // 2. RU WED ("увеличение урона от стихий от умений атак")
    let wed_raw = "\
Класс предмета: Двуручные мечи
Редкость: Редкий
Громадный укол
Жуткий длинный меч
--------
Физический урон: 54-112
Шанс крит. попадания: 5.00%
Атак в секунду: 1.20
--------
Уровень предмета: 67
--------
{ Префикс \"Неистовствующий\" (Уровень: 2) — Урон, Стихийный, Огонь, Холод, Молния }
111(100-119)% увеличение урона от стихий от умений атак";
    let wed_item = parse_item(wed_raw).expect("valid RU 2H sword");
    let wed_rep = score_rare_item(&wed_item);
    let wed = wed_rep
        .breakdown
        .iter()
        .find(|f| f.label.contains("урона от стихий от умений атак"))
        .expect("RU WED factor present");
    assert!(wed.points >= 15, "T2 111% RU WED must score Top, got {}", wed.points);

    // 3. Hybrid Armour + Evasion Body Armour (895 AR + 817 EV = 1712 combined)
    let chest_raw = "\
Класс предмета: Нательные доспехи
Редкость: Редкий
Болезненная крепкая шкура
Доспех лиходея
--------
Броня: 895 (augmented)
Уклонение: 817 (augmented)
--------
Уровень предмета: 71
--------
{ Суффикс \"йети\" (Уровень: 5) — Стихийный, Холод, Сопротивление }
+25(21-25)% к сопротивлению холоду";
    let chest = parse_item(chest_raw).expect("valid hybrid chest");
    let chest_rep = score_rare_item(&chest);
    let hybrid_def = chest_rep
        .breakdown
        .iter()
        .find(|f| f.label.contains("AR 895") && f.label.contains("EV 817"))
        .expect("hybrid AR/EV combined factor present");
    assert_eq!(hybrid_def.points, 15, "combined 1712 AR+EV body must score Top (+15)");

    // 4. Low-tier RU Waystone with tiny 5%/6% extra ele damage + RU Pack/Maps headers
    let ws_raw = "\
Класс предмета: Путевые камни
Редкость: Редкий
Хаотический прогресс
Путевой камень (Ур. 3)
--------
Уровень монстров: 67
Доступно возрождений: 2 (augmented)
Размер групп монстров: +15% (augmented)
Редкость монстров: +18% (augmented)
Шанс выпадения путевого камня: +60% (augmented)
--------
Уровень предмета: 69
--------
{ Префикс \"Адский\" (Уровень: 1) }
Монстры наносят 5(5-9)% от их урона в виде дополнительного урона от огня
{ Префикс \"Громовой\" (Уровень: 1) }
Монстры наносят 6(5-9)% от их урона в виде дополнительного урона от молнии";
    let ws = parse_item(ws_raw).expect("valid RU waystone");
    let ws_rep = score_rare_item(&ws);
    assert!(
        ws_rep.highlights.iter().any(|h| h.contains("Pack +15%")),
        "RU Pack Size header must be parsed: {:?}",
        ws_rep.highlights
    );
    assert!(
        ws_rep.highlights.iter().any(|h| h.contains("Waystones +60%")),
        "RU Waystone Drop Chance header must be parsed: {:?}",
        ws_rep.highlights
    );
    assert_ne!(
        ws_rep.suggested_action, "trash",
        "Tier 3 map with tiny 5%+6% extra ele damage must not be flagged lethal DANGER, got score {}",
        ws_rep.score
    );
}

#[test]
fn scores_es_body_armour_without_double_counting_local_es() {
    let raw = "\
Item Class: Body Armours
Rarity: Rare
Astral Shroud
Vile Robe
--------
Energy Shield: 620 (augmented)
--------
Item Level: 81
--------
115% increased Energy Shield
+40% to Fire Resistance
+38% to Cold Resistance";
    let item = parse_item(raw).expect("valid ES chest");
    let report = score_rare_item(&item);
    assert!(report.breakdown.iter().any(|f| f.label.contains("ES 620") && f.points == 15));
    // Local % ES mod should be 0 (already reflected in ES 620)
    assert!(
        report
            .breakdown
            .iter()
            .any(|f| f.label.contains("115% increased Energy Shield") && f.points == 0),
        "local ES roll should not double-count on top of ES 620: {:?}",
        report.breakdown
    );
}

#[test]
fn scores_sekhema_relic_and_precursor_tablet_fairly() {
    let relic_raw = "\
Класс предмета: Реликвии
Редкость: Волшебный
Стойкая урна завоевателя
--------
Уровень предмета: 78
--------
+32% к сопротивлению чести
Боссы получают 18% увеличенный урон";
    let relic = parse_item(relic_raw).expect("valid RU relic");
    let relic_report = score_rare_item(&relic);
    assert!(
        relic_report.score >= 68,
        "expected strong Sekhema Relic score, got {} ({:?})",
        relic_report.score,
        relic_report.breakdown
    );
    assert_eq!(relic_report.suggested_action, "sell");

    let tablet_raw = "\
Item Class: Precursor Tablets
Rarity: Magic
Bountiful Breach Precursor Tablet of the Hoard
--------
Item Level: 80
--------
8% increased Quantity of Items found in your Maps
18% increased Rarity of Items found in your Maps";
    let tablet = parse_item(tablet_raw).expect("valid EN tablet");
    let tablet_report = score_rare_item(&tablet);
    assert!(
        tablet_report.score >= 68,
        "expected strong Tablet score, got {} ({:?})",
        tablet_report.score,
        tablet_report.breakdown
    );
    assert_eq!(tablet_report.suggested_action, "sell");
}

#[test]
fn parses_fractured_and_desecrated_ru_headers_cleanly() {
    let raw = "\
Класс предмета: Сапоги
Редкость: Редкий
Отвратительная поступь
Охотничьи ботинки
--------
Уклонение: 98 (augmented)
--------
Уровень предмета: 33
--------
+14% к сопротивлению огню (rune)
--------
{ Расколотое Префикс \"Стремительная\" (Уровень: 3) — Скорость }
25% повышение скорости передвижения
{ Очернённое Суффикс \"магмы\" (Уровень: 2) — Огонь }
+35(31-35)% к сопротивлению огню
--------
Расколотый предмет";
    let item = parse_item(raw).expect("valid RU fractured/desecrated boots");
    assert!(item.mods.iter().any(|m| m.kind == ModKind::Fractured && m.text.contains("25%")));
    assert!(item.mods.iter().any(|m| m.kind == ModKind::Desecrated && m.text.contains("+35%")));
}

#[test]
fn parses_ru_greater_body_rune_for_poe_ninja_lookup() {
    let raw = "\
Класс предмета: Усилители
Редкость: Валюта
Большая руна тела
--------
Размер стопки: 2/10
Руна
--------
Требуется: Уровень 30
--------
Боевое оружие: 7% физического урона от атак похищается в виде здоровья
Жезл или посох: +60 к максимуму энергетического щита
Доспехи: +75 к максимуму здоровья";
    let item = parse_item(raw).expect("valid RU rune");
    assert_eq!(item.canonical_lookup_name, "Greater Body Rune");
    assert_eq!(item.stack_size, Some((2, 10)));
    assert_eq!(item.mods.len(), 0);
}

#[test]
fn credits_combined_hybrid_life_on_armour_helm() {
    let raw = "\
Класс предмета: Шлемы
Редкость: Редкий
Моровая корона
Большой шлем голиафа
--------
Броня: 528 (augmented)
--------
Требуется: Уровень 58, 69 (augmented) Сила
--------
Уровень предмета: 66
--------
{ Префикс \"Пластинчатый\" (Уровень: 4) — Броня }
+123(99-127) к броне
{ Префикс \"Стойкий\" (Уровень: 7) — Здоровье }
+51(40-59) к максимуму здоровья
{ Префикс \"Наутилоидный\" (Уровень: 3) — Здоровье, Броня }
27(27-32)% повышение брони
+26(26-32) к максимуму здоровья
{ Суффикс \"шторма\" (Уровень: 6) — Стихийный, Молния, Сопротивление }
+19(16-20)% к сопротивлению молнии
{ Суффикс \"уместности\" (Уровень: 5) }
15% снижение требований к характеристикам";
    let item = parse_item(raw).expect("valid RU hybrid life helm");
    let report = score_rare_item(&item);
    // Combined +77 Life restores +5 points over split (+7 +2), moving score from 30 to 35
    assert!(
        report.score >= 35,
        "expected combined hybrid life score >= 35, got {} ({:?})",
        report.score,
        report.breakdown
    );
}

#[test]
fn does_not_promote_low_t2_iir_to_good_on_boots() {
    let raw = "\
Класс предмета: Сапоги
Редкость: Редкий
Разрушительная колея
Искусные сандалии
--------
Энергетический щит: 70
--------
Уровень предмета: 65
--------
{ Префикс \"Молниеносная\" (Уровень: 2) — Скорость }
30% повышение скорости передвижения
{ Суффикс \"захвата\" (Уровень: 2) — Выпадение }
11(11-14)% повышение редкости найденных предметов
{ Суффикс \"грозовой тучи\" (Уровень: 5) — Стихийный, Молния, Сопротивление }
+21(21-25)% к сопротивлению молнии";
    let item = parse_item(raw).expect("valid RU boots");
    let report = score_rare_item(&item);
    let iir = report
        .breakdown
        .iter()
        .find(|f| f.label.contains("редкости"))
        .expect("IIR factor");
    assert_eq!(iir.quality, RollQuality::Mid, "11% IIR should stay Mid even at T2");
}

#[test]
fn caps_campaign_ilvl58_armour_at_grade_b() {
    let raw = "\
Класс предмета: Нательные доспехи
Редкость: Редкий
Гипнотический подбой
Доспех поединщика
--------
Броня: 418
--------
Требуется: Уровень 54, 86 Сила
--------
Уровень предмета: 58
--------
{ Префикс \"Баронский\" (Уровень: 7) }
+35(34-37) к духу
{ Префикс \"Сильный\" (Уровень: 9) — Здоровье }
+71(60-79) к максимуму здоровья
{ Суффикс \"моржа\" (Уровень: 4) — Стихийный, Холод, Сопротивление }
+29(26-30)% к сопротивлению холоду
{ Суффикс \"грозовой тучи\" (Уровень: 5) — Стихийный, Молния, Сопротивление }
+21(21-25)% к сопротивлению молнии";
    let item = parse_item(raw).expect("valid RU campaign chest");
    let report = score_rare_item(&item);
    assert!(report.score <= 64, "campaign ilvl 58 chest should cap at Grade B, got {}", report.score);
    assert_eq!(report.grade, "B");
    assert_eq!(report.suggested_action, "keep");
}

#[test]
fn computes_cross_tier_roll_pct_and_tier_range_for_mods() {
    let raw = "\
Класс предмета: Сапоги
Редкость: Редкий
Стремительные ботфорты
Шёлковые туфли
--------
Уровень предмета: 75
--------
{ Префикс \"Молниеносная\" (Уровень: 2) — Скорость }
30% повышение скорости передвижения
{ Суффикс \"льда\" (Уровень: 3) — Стихийный, Холод, Сопротивление }
+32(31-35)% к сопротивлению холоду";
    let item = parse_item(raw).expect("valid RU boots");
    let report = score_rare_item(&item);

    let cold = report
        .breakdown
        .iter()
        .find(|f| f.label.contains("холоду"))
        .expect("cold res factor present");
    assert_eq!(cold.tier, Some(3));
    assert_eq!(cold.min_value, Some(6.0));
    assert_eq!(cold.max_value, Some(45.0));
    assert_eq!(cold.roll_pct, Some(67));
    assert_eq!(
        item.mods.iter().find(|m| m.text.contains("холоду")).and_then(|m| m.roll_range.as_deref()),
        Some("31-35")
    );

    let ms = report
        .breakdown
        .iter()
        .find(|f| f.label.contains("передвижения"))
        .expect("ms factor present");
    assert_eq!(ms.min_value, Some(10.0));
    assert_eq!(ms.max_value, Some(35.0));
    assert_eq!(ms.roll_pct, Some(80));
}

#[test]
fn buckler_t2_life_is_not_100pct_and_reduced_crit_taken_is_not_top_crit_multi() {
    let raw = "\
Класс предмета: Тарджеты
Редкость: Редкий
Агонический надзор
Тарджет на меху мамонта
--------
Шанс блока: 25%
Броня: 132 (augmented)
Уклонение: 120 (augmented)
--------
Уровень предмета: 68
--------
{ Префикс \"Живучий\" (Уровень: 2) — Здоровье }
+168(160-179) к максимуму здоровья
{ Суффикс \"гнёта\" (Уровень: 4) — Урон, Критический }
34(28-34)% уменьшение дополнительного критического урона от ударов по вам
{ Суффикс \"тюленя\" (Уровень: 8) — Стихийный, Холод, Сопротивление }
+8(6-10)% к сопротивлению холоду";
    let item = parse_item(raw).expect("valid RU buckler");
    let report = score_rare_item(&item);

    let life = report
        .breakdown
        .iter()
        .find(|f| f.label.contains("здоровья"))
        .expect("life factor");
    assert!(life.roll_pct.unwrap_or(100) < 95, "T2 168(160-179) life must not show 100%: {:?}", life);
    assert!(life.max_value.unwrap_or(0.0) >= 199.0);

    let red_crit = report
        .breakdown
        .iter()
        .find(|f| f.label.contains("уменьшение дополнительного критического"))
        .expect("reduced crit taken factor");
    assert_ne!(red_crit.quality, RollQuality::Top, "defensive reduced crit taken must not score as Top offensive crit");
    assert!(red_crit.points <= 6);
}

#[test]
fn jewel_uses_exact_in_tier_roll_range_not_forced_t1_top() {
    let raw = "\
Класс предмета: Самоцветы
Редкость: Редкий
Ветреная лучина
Изумруд
--------
Уровень предмета: 51
--------
{ Префикс \"Боевой\" (Уровень: 1) — Урон, Атака }
17(10-20)% увеличение урона в ближнем бою
{ Префикс \"Грозовой\" (Уровень: 1) — Урон, Молния }
11(10-15)% увеличение урона от молнии";
    let item = parse_item(raw).expect("valid RU emerald jewel");
    let report = score_rare_item(&item);

    let melee = report
        .breakdown
        .iter()
        .find(|f| f.label.contains("ближнем"))
        .expect("melee mod");
    assert_eq!(melee.min_value, Some(10.0));
    assert_eq!(melee.max_value, Some(20.0));
    assert_eq!(melee.roll_pct, Some(70));

    let light = report
        .breakdown
        .iter()
        .find(|f| f.label.contains("молнии"))
        .expect("lightning mod");
    assert_eq!(light.min_value, Some(10.0));
    assert_eq!(light.max_value, Some(15.0));
    assert_eq!(light.roll_pct, Some(20));
    assert_ne!(light.quality, RollQuality::Top, "low roll 11(10-15)% on jewel must not be forced Top");
}

#[test]
fn scores_quiver_projectile_speed_and_bounds_for_regen_deflection_cooldown() {
    let quiver_raw = "\
Item Class: Quivers
Rarity: Rare
Rage Spire
Serrated Quiver
--------
Item Level: 67
--------
{ Prefix Modifier \"Tempered\" (Tier: 2) — Damage, Physical, Attack }
Adds 13(10-15) to 26(18-26) Physical Damage to Attacks
{ Prefix Modifier \"Quick\" (Tier: 3) — Speed }
26(26-30)% increased Projectile Speed
{ Prefix Modifier \"Perforating\" (Tier: 4) — Damage }
26(26-30)% increased Damage with Bow Skills
{ Suffix Modifier \"of the Falcon\" (Tier: 5) — Attribute }
+20(17-20) to Dexterity";
    let q = parse_item(quiver_raw).expect("valid EN quiver");
    let q_rep = score_rare_item(&q);
    let ps = q_rep
        .breakdown
        .iter()
        .find(|f| f.label.contains("Projectile Speed"))
        .expect("projectile speed factor");
    assert!(ps.points >= 12, "26% Projectile Speed on quiver should score >= 12, got {}", ps.points);
    assert_eq!(ps.min_value, Some(10.0));
    assert_eq!(ps.max_value, Some(40.0));

    let chest_raw = "\
Item Class: Body Armours
Rarity: Rare
Rift Coat
Heroic Armour
--------
Armour: 460 (augmented)
Evasion Rating: 419 (augmented)
--------
Item Level: 67
--------
{ Suffix Modifier \"of Curvation\" (Tier: 4) — Evasion }
Gain Deflection Rating equal to 16(15-17)% of Evasion Rating
{ Suffix Modifier \"of Recuperation\" (Tier: 4) — Life }
20.5(18.1-23) Life Regeneration per second";
    let c = parse_item(chest_raw).expect("valid EN chest");
    let c_rep = score_rare_item(&c);
    let regen = c_rep
        .breakdown
        .iter()
        .find(|f| f.label.contains("Life Regeneration"))
        .expect("regen factor");
    assert_eq!(regen.min_value, Some(1.0));
    assert_eq!(regen.max_value, Some(36.0));
    let defl = c_rep
        .breakdown
        .iter()
        .find(|f| f.label.contains("Deflection Rating"))
        .expect("deflection factor");
    assert_eq!(defl.min_value, Some(8.0));
    assert_eq!(defl.max_value, Some(26.0));
}

#[test]
fn poe2db_separates_hybrid_life_from_pure_life_and_skips_local_armour_es() {
    let raw = "\
Item Class: Body Armours
Rarity: Rare
Doom Skin
Tideseer Mantle
--------
Armour: 380 (augmented)
Energy Shield: 114 (augmented)
--------
Item Level: 69
--------
{ Prefix Modifier \"Fecund\" (Tier: 4) — Life }
+162(160-179) to maximum Life
{ Prefix Modifier \"Visionary's\" (Tier: 2) — Life, Armour, Energy Shield }
36(33-38)% increased Armour and Energy Shield
+39(33-41) to maximum Life
{ Suffix Modifier \"of the Sage\" (Tier: 3) — Attribute }
+25(25-27) to Intelligence";
    let item = parse_item(raw).expect("valid EN body armour");
    assert_eq!(item.open_prefixes, Some(1), "hybrid prefix must count as 1 prefix");
    let hybrid_life_mod = item
        .mods
        .iter()
        .find(|m| m.text.contains("+39"))
        .expect("hybrid life mod");
    assert!(hybrid_life_mod.is_hybrid);
    assert_eq!(hybrid_life_mod.tier, Some(2));

    let rep = score_rare_item(&item);
    let pure_life = rep.breakdown.iter().find(|f| f.label.contains("+162")).unwrap();
    assert_eq!(pure_life.min_value, Some(10.0));
    assert_eq!(pure_life.max_value, Some(250.0));

    let hyb_life = rep.breakdown.iter().find(|f| f.label.contains("+39")).unwrap();
    assert_eq!(hyb_life.min_value, Some(7.0));
    assert_eq!(hyb_life.max_value, Some(49.0));

    let local_es = rep.breakdown.iter().find(|f| f.label.contains("36% increased Armour")).unwrap();
    assert_eq!(local_es.points, 0, "local %Armour/ES on body armour must not score as +ES");
}

#[test]
fn joins_multiline_unique_mod_and_strips_unscalable_suffix() {
    let raw = "\
Item Class: Staves
Rarity: Unique
The Searing Touch
Pyrophyte Staff
--------
Item Level: 67
--------
{ Unique Modifier }
51(51-62)% more Spell Fire Damage
{ Unique Modifier }
Ignites you inflict spread to other Enemies that
stay within 1.5 metres for 0.5 seconds — Unscalable Value";
    let item = parse_item(raw).expect("valid unique staff");
    assert_eq!(item.mods.len(), 2, "wrapped unique mod should join into 1 mod: {:?}", item.mods);
    assert!(item.mods[1].text.contains("Ignites you inflict spread to other Enemies that stay within 1.5 metres"));
    assert!(!item.mods[1].text.contains("Unscalable Value"));
}

#[test]
fn poe2db_emits_tier_bands_avg_bounds_and_safe_waystone_juice() {
    let sword_raw = "\
Item Class: One Hand Swords
Rarity: Rare
Vengeance Saw
Mortuary Sword
--------
Physical Damage: 50-83 (augmented)
Cold Damage: 27-39 (cold)
Critical Hit Chance: 5.00%
Attacks per Second: 1.45
--------
Item Level: 67
--------
{ Prefix Modifier \"Catalysing\" (Tier: 6) — Damage, Elemental, Fire, Cold, Lightning }
25(19-35)% increased Elemental Damage with Attacks
{ Prefix Modifier \"Frozen\" (Tier: 5) — Damage, Elemental, Cold, Attack }
Adds 27(22-29) to 39(34-44) Cold Damage";
    let sword = parse_item(sword_raw).expect("valid EN sword");
    let rep = score_rare_item(&sword);

    let wed = rep
        .breakdown
        .iter()
        .find(|f| f.label.contains("Elemental Damage"))
        .expect("wed factor");
    assert_eq!(wed.quality, RollQuality::Weak, "T6 25% WED on weapon should not be Good");
    assert!(wed.tier_bands.len() >= 5, "expected poe2db tier_bands on WED");

    let cold = rep
        .breakdown
        .iter()
        .find(|f| f.label.contains("Cold Damage"))
        .expect("cold factor");
    assert!(cold.is_avg_bounds, "dual flat damage should flag is_avg_bounds");
    assert!(cold.min_value.is_some() && cold.max_value.is_some());
    assert!(cold.tier_bands.len() >= 5);

    let ws_raw = "\
Item Class: Waystones
Rarity: Rare
Arcane Control
Waystone (Tier 1)
--------
Monster Level: 65
Revives Available: 2 (augmented)
Item Rarity: +25% (augmented)
Pack Size: +7% (augmented)
Waystone Drop Chance: +60% (augmented)
--------
Item Level: 67
--------
{ Prefix Modifier \"Tough\" (Tier: 1) }
13(10-14)% more Monster Life";
    let ws = parse_item(ws_raw).expect("valid waystone");
    let ws_rep = score_rare_item(&ws);
    assert!(ws_rep.highlights.iter().any(|h| h == "Rarity +25%"));
    assert!(ws_rep.highlights.iter().any(|h| h == "Pack +7%"));
    assert!(ws_rep.highlights.iter().any(|h| h == "Waystones +60%"));
    assert!(ws_rep.highlights.iter().any(|h| h == "Revives 2"));
    assert!(ws_rep.breakdown.iter().all(|f| f.tier.is_none()), "waystone mods should omit T1 noise");
    assert!(!ws_rep.summary_en.contains("0 warning"));
}

#[test]
fn v016_craft_diff_tracks_exalt_miss_win_chaos_and_magic_to_rare() {
    use std::collections::VecDeque;

    let mut hist: VecDeque<CraftSnapshot> = VecDeque::new();

    // 1. Magic boots -> Regal to Rare (name changes!)
    let magic_raw = "\
Item Class: Boots
Rarity: Magic
Sprinter's Secutor Greaves
--------
Item Level: 82
--------
{ Prefix Modifier \"Sprinter's\" (Tier: 1) }
35(35-35)% increased Movement Speed";
    let magic_item = parse_item(magic_raw).unwrap();
    let magic_rep = score_rare_item(&magic_item);
    assert!(compute_craft_diff(
        &mut hist,
        &magic_item,
        Some(magic_rep.score),
        Some(&magic_rep.grade),
        &magic_rep.breakdown,
        1000
    )
    .is_none());

    let regaled_raw = "\
Item Class: Boots
Rarity: Rare
Storm Stride
Secutor Greaves
--------
Item Level: 82
--------
{ Prefix Modifier \"Sprinter's\" (Tier: 1) }
35(35-35)% increased Movement Speed
{ Suffix Modifier \"of the Ice\" (Tier: 2) }
+39(36-40)% to Cold Resistance";
    let regaled_item = parse_item(regaled_raw).unwrap();
    let regaled_rep = score_rare_item(&regaled_item);
    let diff1 = compute_craft_diff(
        &mut hist,
        &regaled_item,
        Some(regaled_rep.score),
        Some(&regaled_rep.grade),
        &regaled_rep.breakdown,
        1020,
    )
    .expect("Magic -> Rare Regal should emit CraftDiff");
    assert_eq!(diff1.outcome, "win");
    assert!(diff1.added_mods.iter().any(|m| m.contains("Cold Resistance")));
    assert!(diff1.score_delta > 0);

    // 2. Re-hover unchanged item -> must return None
    assert!(compute_craft_diff(
        &mut hist,
        &regaled_item,
        Some(regaled_rep.score),
        Some(&regaled_rep.grade),
        &regaled_rep.breakdown,
        1030
    )
    .is_none());

    // 3. Chaos swap: Cold Res removed, Light Radius added -> miss
    let chaosed_raw = "\
Item Class: Boots
Rarity: Rare
Storm Stride
Secutor Greaves
--------
Item Level: 82
--------
{ Prefix Modifier \"Sprinter's\" (Tier: 1) }
35(35-35)% increased Movement Speed
{ Suffix Modifier \"of Radiance\" (Tier: 5) }
10% increased Light Radius";
    let chaosed_item = parse_item(chaosed_raw).unwrap();
    let chaosed_rep = score_rare_item(&chaosed_item);
    let diff2 = compute_craft_diff(
        &mut hist,
        &chaosed_item,
        Some(chaosed_rep.score),
        Some(&chaosed_rep.grade),
        &chaosed_rep.breakdown,
        1040,
    )
    .expect("Chaos swap should emit CraftDiff");
    assert_eq!(diff2.outcome, "miss");
    assert!(diff2.removed_mods.iter().any(|m| m.contains("Cold Resistance")));
    assert!(diff2.added_mods.iter().any(|m| m.contains("Light Radius")));
}

#[test]
fn v016_scorer_regressions_body_bricked_tablet_implicit_and_waystone_crit() {
    // 1. Damnation Salvation: ES 209 Body Armour with 0P/2S and T6 Thorns -> NOT CRAFT, low score
    let damnation_raw = "\
Item Class: Body Armours
Rarity: Rare
Damnation Salvation
Havoc Raiment
--------
Energy Shield: 209 (augmented)
--------
Item Level: 78
--------
{ Prefix Modifier \"Duchess'\" (Tier: 5) }
+45(43-47) to Spirit
{ Prefix Modifier \"Incandescent\" (Tier: 3) }
+78(68-82) to maximum Energy Shield
{ Prefix Modifier \"Thorny\" (Tier: 6) }
5(4-6) to 10(8-12) Physical Thorns damage
{ Suffix Modifier \"of the Storm\" (Tier: 3) }
+35(31-35)% to Lightning Resistance";
    let damn = parse_item(damnation_raw).unwrap();
    let damn_rep = score_rare_item(&damn);
    assert_ne!(
        damn_rep.suggested_action, "craft",
        "ES 209 Body Armour with 0 open Prefixes must NOT be marked CRAFT (got score {})",
        damn_rep.score
    );
    assert!(
        damn_rep.score < 48,
        "Bricked-prefix ES 209 Body Armour should score < 48, got {}",
        damn_rep.score
    );

    // 2. Adorned Coat: Bleed Immune base implicit is surfaced as affix_kind = "implicit"
    let adorned_raw = "\
Item Class: Body Armours
Rarity: Rare
Rapture Suit
Adorned Coat
--------
Evasion Rating: 555 (augmented)
--------
Item Level: 77
--------
{ Implicit Modifier }
You are Immune to Bleeding
--------
{ Prefix Modifier \"Rapturous\" (Tier: 2) }
+201(200-224) to maximum Life
{ Suffix Modifier \"of the Ice\" (Tier: 2) }
+39(36-40)% to Cold Resistance";
    let adorned = parse_item(adorned_raw).unwrap();
    let adorned_rep = score_rare_item(&adorned);
    let bleed_imp = adorned_rep
        .breakdown
        .iter()
        .find(|f| f.label.contains("Immune to Bleeding"))
        .expect("Notable base implicit must be visible in breakdown");
    assert_eq!(bleed_imp.affix_kind.as_deref(), Some("implicit"));
    let life_f = adorned_rep
        .breakdown
        .iter()
        .find(|f| f.label.contains("maximum Life"))
        .unwrap();
    assert_eq!(life_f.affix_kind.as_deref(), Some("prefix"));

    // 3. Tablet with "10 uses remaining" & fixed "Adds Vaal Beacons" -> chip in highlights, not rolled mod
    let tab_raw = "\
Item Class: Tablets
Rarity: Magic
Collector's Temple Tablet
--------
Item Level: 77
--------
10 uses remaining
--------
Adds Vaal Beacons to a Map
{ Prefix Modifier (Tier: 1) }
11(8-12)% increased Rarity of Items found in Map";
    let tab = parse_item(tab_raw).unwrap();
    let tab_rep = score_rare_item(&tab);
    assert!(tab_rep.highlights.iter().any(|h| h == "Uses 10"));
    assert!(!tab_rep.breakdown.iter().any(|f| f.label.contains("uses remaining")));
    assert!(!tab_rep.summary_en.contains("Tower"));

    // 4. Normal (white) Ritual Tablet -> scored cleanly with craft hint, never blank cache miss
    let white_tab_raw = "\
Item Class: Tablets
Rarity: Normal
Ritual Tablet
--------
Item Level: 78
--------
10 uses remaining";
    let white_tab = parse_item(white_tab_raw).unwrap();
    let white_v = crate::ai::deterministic_fallback(&white_tab, None, 2.0, "en");
    assert_eq!(white_v.action, crate::ai::VerdictAction::Craft);
    assert!(white_v.highlights.iter().any(|h| h == "Uses 10"));

    // 5. Waystone hybrid Monster Crit (2 lines) -> counted as ONE dangerous mod, not 2
    let crit_ws_raw = "\
Item Class: Waystones
Rarity: Rare
Destiny Panorama
Waystone (Tier 11)
--------
Item Level: 77
--------
{ Suffix Modifier \"of Deadliness\" (Tier: 1) }
Monsters have 204% increased Critical Hit Chance
Monsters have +24% Critical Damage Bonus
{ Suffix Modifier \"of Exposure\" (Tier: 1) }
-8% maximum Player Resistances";
    let crit_ws = parse_item(crit_ws_raw).unwrap();
    let crit_rep = score_rare_item(&crit_ws);
    assert!(
        crit_rep.summary_en.contains("2 dangerous mods"),
        "Hybrid crit suffix must count as 1 dangerous mod (+ max res = 2), got: {}",
        crit_rep.summary_en
    );

    // 6. Trade query options: default securable + optional this_base_only
    let (q, base_filters) = crate::market::trade_api::build_trade2_query_with_options(
        &adorned,
        vec![],
        vec![],
        0.85,
        "securable",
        true,
    );
    assert_eq!(q["status"]["option"], "securable");
    assert_eq!(q["type"], "Adorned Coat");
    assert!(base_filters.iter().any(|b| b == "Adorned Coat"));

    // 7. CraftPlan respects ROI guard and never emits Prefix step on 0P/2S
    let empty_icons = std::collections::HashMap::new();
    let no_prices = |_: &str| -> Option<f64> { Some(1.0) };
    let damn_plan = build_craft_plan(&damn, Some(damn_rep.score), &damn_rep.breakdown, &no_prices, &empty_icons, "en");
    assert!(damn_plan.is_none(), "Bricked ES 209 chest must not get a craft plan");

    // 8. Boots without MS but strong T1/T2 rolls + 1 open Prefix -> 1-Exalt MS gamble CraftPlan!
    let boots_raw = "\
Item Class: Boots
Rarity: Rare
Doom Hoof
Elaborate Sandals
--------
Energy Shield: 114 (augmented)
--------
Item Level: 79
--------
{ Prefix Modifier \"Rapturous\" (Tier: 1) }
+141(130-159) to maximum Life
{ Prefix Modifier \"Incandescent\" (Tier: 1) }
+50(45-60) to maximum Energy Shield
{ Suffix Modifier \"of the Storm\" (Tier: 2) }
+39(36-40)% to Lightning Resistance
{ Suffix Modifier \"of the Worthy\" (Tier: 3) }
25% reduced Attribute Requirements";
    let boots = parse_item(boots_raw).unwrap();
    let boots_rep = score_rare_item(&boots);
    assert_eq!(boots_rep.suggested_action, "craft");
    assert!(boots_rep.summary_en.contains("Movement Speed"));
    let boots_plan = build_craft_plan(&boots, Some(boots_rep.score), &boots_rep.breakdown, &no_prices, &empty_icons, "ru")
        .expect("Strong boots with 1 open prefix should suggest 1-Exalt MS gamble");
    assert_eq!(boots_plan.primary[0].currency_id, "exalt");
    assert!(boots_plan.primary[0].text.contains("скорости бега"));

    // 9. Dire Grasp: filler-soup gloves (0 Life, 0 Res, 0 Attack Speed, only Mana + Mana on Kill + Armour-to-Ele + T5 flat)
    // must NOT be inflated to Rank A / 69 CRAFT.
    let dire_raw = "\
Item Class: Gloves
Rarity: Rare
Dire Grasp
Steelmail Gauntlets
--------
Armour: 120
--------
Item Level: 79
--------
{ Prefix Modifier (Tier: 2) }
+100(95-109) to maximum Mana
{ Prefix Modifier (Tier: 5) }
Adds 1(1-2) to 30(25-32) Lightning damage to Attacks
{ Suffix Modifier (Tier: 2) }
+32(28-35)% of Armour also applies to Elemental Damage
{ Suffix Modifier (Tier: 3) }
Gain 24(20-26) Mana per enemy killed
{ Suffix Modifier (Tier: 5) }
11(10-14)% increased Critical Hit Chance";
    let dire = parse_item(dire_raw).unwrap();
    let dire_rep = score_rare_item(&dire);
    assert!(
        dire_rep.score < 50,
        "Filler gloves with 0 Life / 0 Res / 0 Atk Speed must not inflate to Rank A, got {}",
        dire_rep.score
    );
}

#[test]
fn v017_craft_odds_hybrids_and_scorer_calibrations() {
    use std::collections::HashMap;
    let empty_icons: HashMap<String, String> = HashMap::new();
    let sample_prices = |name: &str| -> Option<f64> {
        match name {
            "Exalted Orb" => Some(1.0),
            "Omen of Sinistral Exaltation" => Some(25.0),
            "Greater Exalted Orb" => Some(8.0),
            _ => None,
        }
    };

    // 1. Real 1-step Craft Probability Engine on STR Boots missing Movement Speed (1P / 1S open):
    // Sinistral Exalt (prefix-only) must have ~2x higher MS odds than plain Exalt (50/50 P/S split),
    // and Greater Exalt (ilvl >= 55) must raise MS odds further by filtering low tiers.
    let boots_raw = "\
Item Class: Boots
Rarity: Rare
Storm Stride
Ornate Greaves
--------
Armour: 240
--------
Item Level: 82
--------
{ Prefix Modifier \"Athlete's\" (Tier: 2) }
+135(130-149) to maximum Life
{ Prefix Modifier \"Plated\" (Tier: 2) }
+150(140-165) to Armour
{ Suffix Modifier \"of the Ice\" (Tier: 2) }
+38(36-40)% to Cold Resistance
{ Suffix Modifier \"of Magma\" (Tier: 2) }
+39(36-40)% to Fire Resistance";
    let boots = parse_item(boots_raw).unwrap();
    let ms_target: &[(&str, f64)] = &[("MovementVelocity", 25.0)];
    let plain_odds = crate::parser::poe2db::compute_step_odds(&boots, true, ms_target, 0, false)
        .expect("boots_str MS odds computed");
    let sinistral_odds = crate::parser::poe2db::compute_step_odds(&boots, true, ms_target, 0, true)
        .expect("sinistral MS odds computed");
    let greater_odds = crate::parser::poe2db::compute_step_odds(&boots, true, ms_target, 55, true)
        .expect("greater prefix MS odds computed");
    assert!(
        sinistral_odds.hit_pct > plain_odds.hit_pct * 1.8,
        "Sinistral ({}) should be ~2x plain Exalt ({})",
        sinistral_odds.hit_pct,
        plain_odds.hit_pct
    );
    assert!(
        greater_odds.hit_pct > sinistral_odds.hit_pct,
        "Greater Exalt (ilvl>=55: {}) should beat plain prefix pool ({})",
        greater_odds.hit_pct,
        sinistral_odds.hit_pct
    );
    let boots_rep = score_rare_item(&boots);
    let boots_plan = build_craft_plan(&boots, Some(boots_rep.score), &boots_rep.breakdown, &sample_prices, &empty_icons, "en")
        .expect("boots plan");
    assert!(boots_plan.primary[0].hit_pct.is_some_and(|p| p >= 5.0), "structured hit_pct badge set: {:?}", boots_plan.primary[0].hit_pct);
    assert!(boots_plan.primary[0].tooltip.contains("avg"), "expected cost shown in tooltip: {}", boots_plan.primary[0].tooltip);

    // 2. Hybrid 2nd-line affix_type inheritance without double-counting open_prefixes/open_suffixes
    let staff_raw = "\
Item Class: Staves
Rarity: Rare
Sorrow Branch
Ashen Staff
--------
Item Level: 65
--------
{ Prefix Modifier \"Wizard's\" (Tier: 7) }
40(32-44)% more Spell Damage
{ Prefix Modifier \"Apprentice's\" (Tier: 7) }
14(11-16)% more Spell Damage
+39(34-42) to maximum Mana
{ Prefix Modifier \"Chalybeous\" (Tier: 2) }
+268(260-290) to maximum Mana
{ Suffix Modifier \"of Skill\" (Tier: 5) }
40(35-44)% increased Mana Regeneration Rate
{ Suffix Modifier \"of Light\" (Tier: 2) }
+27(21-40) to Accuracy Rating
10% increased Light Radius";
    let staff = parse_item(staff_raw).unwrap();
    assert_eq!(staff.open_prefixes, Some(0), "3 prefixes (1 hybrid 2-line) -> 0P");
    assert_eq!(staff.open_suffixes, Some(1), "2 suffixes (1 hybrid 2-line) -> 1S, not 0S!");
    let hyb_mana = staff.mods.iter().find(|m| m.text == "+39 to maximum Mana").unwrap();
    assert_eq!(hyb_mana.affix_type, Some(crate::parser::AffixType::Prefix));
    assert!(hyb_mana.is_hybrid && hyb_mana.is_hybrid_continuation);
    let hyb_light = staff.mods.iter().find(|m| m.text.contains("Light Radius")).unwrap();
    assert_eq!(hyb_light.affix_type, Some(crate::parser::AffixType::Suffix));
    assert!(hyb_light.is_hybrid && hyb_light.is_hybrid_continuation);

    // 3. Quiver without +Projectile Skills (Hypnotic Flight): Life/Mana on Kill T1 must NOT be gold Top,
    // score must cap <= 82 (Rank A), and Vaal step must NOT mention Quality/Sockets.
    let quiver_raw = "\
Item Class: Quivers
Rarity: Rare
Hypnotic Flight
Two-Point Quiver
--------
Item Level: 81
--------
{ Prefix Modifier \"Incisive\" (Tier: 2) }
38(36-40)% increased Damage with Bow Skills
{ Prefix Modifier \"Electrocuting\" (Tier: 2) }
Adds 2(1-3) to 45(42-48) Lightning damage to Attacks
{ Prefix Modifier \"Glaciated\" (Tier: 2) }
Adds 14(12-16) to 24(22-26) Cold damage to Attacks
{ Suffix Modifier \"of Mastery\" (Tier: 1) }
14(14-16)% increased Attack Speed
{ Suffix Modifier \"of Osmosis\" (Tier: 1) }
Gain 21(20-27) Mana per enemy killed
{ Suffix Modifier \"of the Leech\" (Tier: 1) }
Gain 51(45-53) Life per enemy killed";
    let quiver = parse_item(quiver_raw).unwrap();
    let q_rep = score_rare_item(&quiver);
    assert!(q_rep.score <= 82, "Quiver without +Skills must cap at Rank A (<=82), got {}", q_rep.score);
    let mana_kill = q_rep.breakdown.iter().find(|f| f.label.contains("Mana per enemy killed")).unwrap();
    assert_ne!(mana_kill.quality, RollQuality::Top, "T1 Mana on Kill must not turn gold Top");
    let q_plan = build_craft_plan(&quiver, Some(q_rep.score), &q_rep.breakdown, &sample_prices, &empty_icons, "en")
        .expect("quiver 6/6 plan");
    assert!(
        !q_plan.primary.iter().any(|s| s.text.contains("Quality/Sockets")),
        "Quiver must never suggest Quality/Sockets before Vaal"
    );

    // 4. Amulet without +Skills (Beast Charm): caps <= 82, Anoint promoted to primary, Vaal says Anoint (not Quality/Sockets)
    let amu_raw = "\
Item Class: Amulets
Rarity: Rare
Beast Charm
Lunar Amulet
--------
Item Level: 67
--------
{ Prefix Modifier \"Athlete's\" (Tier: 2) }
+123(120-139) to maximum Life
{ Prefix Modifier \"Duchess'\" (Tier: 3) }
+40(38-42) to Spirit
{ Prefix Modifier \"Runic\" (Tier: 2) }
34(31-36)% increased Spell Damage
{ Suffix Modifier \"of the Rainbow\" (Tier: 3) }
+14(13-15)% to all Elemental Resistances
{ Suffix Modifier \"of the Sky\" (Tier: 7) }
+9(8-10) to all Attributes
{ Suffix Modifier \"of the Troll\" (Tier: 3) }
20.6(18-22) Life Regeneration per second";
    let amu = parse_item(amu_raw).unwrap();
    let a_rep = score_rare_item(&amu);
    assert!(a_rep.score <= 82, "Amulet without +Skills must cap <= 82, got {}", a_rep.score);
    let a_plan = build_craft_plan(&amu, Some(a_rep.score), &a_rep.breakdown, &sample_prices, &empty_icons, "en")
        .expect("amulet plan");
    assert!(a_plan.primary.iter().any(|s| s.currency_id == "anoint"), "Anoint must be in primary steps");
    assert!(
        !a_plan.primary.iter().any(|s| s.text.contains("Quality/Sockets")),
        "Amulet must not suggest Quality/Sockets before Vaal"
    );

    // 5. Low-defence Shield (Horror Rock): caps <= 76 (not Rank S 91), Rune hint must not mention % phys
    let shield_raw = "\
Item Class: Crest Shields
Rarity: Rare
Horror Rock
Vaal Crest Shield
--------
Block chance: 25%
Armour: 178 (augmented)
Energy Shield: 57 (augmented)
--------
Sockets: S 
--------
Item Level: 81
--------
{ Prefix Modifier \"Athlete's\" (Tier: 3) }
+142(140-159) to maximum Life
{ Prefix Modifier \"Anointed\" (Tier: 6) }
+17(17-46) to Armour
+11(9-15) to maximum Energy Shield
{ Prefix Modifier \"Protector's\" (Tier: 5) }
18(14-20)% increased Armour and Energy Shield
+21(14-24) to Stun Threshold
{ Suffix Modifier \"of the Maelstrom\" (Tier: 3) }
+32(31-35)% to Lightning Resistance
{ Suffix Modifier \"of the Ice\" (Tier: 2) }
+36(36-40)% to Cold Resistance
{ Suffix Modifier \"of Magma\" (Tier: 2) }
+37(36-40)% to Fire Resistance";
    let shield = parse_item(shield_raw).unwrap();
    let s_rep = score_rare_item(&shield);
    assert!(s_rep.score <= 62, "Low-defence 0P shield without +Block/+Skills must cap <= 62, got {}", s_rep.score);
    let strong_shield = parse_item(
        &shield_raw
            .replace("Armour: 178", "Armour: 520")
            .replace("Energy Shield: 57", "Energy Shield: 190"),
    )
    .unwrap();
    let ss_rep = score_rare_item(&strong_shield);
    let s_plan = build_craft_plan(&strong_shield, Some(ss_rep.score), &ss_rep.breakdown, &sample_prices, &empty_icons, "en")
        .expect("shield plan");
    let rune_step = s_plan.primary.iter().find(|s| s.currency_id == "rune").expect("rune step");
    assert!(!rune_step.text.contains("% phys"), "Shield rune hint must not mention % phys: {}", rune_step.text);
    assert!(rune_step.text.contains("1 empty socket:"), "Singular socket text: {}", rune_step.text);

    // 6. Sceptre Allies Crit & Added Attack Damage score > 0; Waystone Ignited Ground triggers penalty
    let sceptre_raw = "\
Item Class: Sceptres
Rarity: Rare
Damnation Weaver
Rattling Sceptre
--------
Spirit: 100
--------
Item Level: 80
--------
{ Prefix Modifier \"Annealed\" (Tier: 4) }
Allies in your Presence deal 7(6-10) to 13(12-17) added Attack Physical Damage
{ Suffix Modifier \"of Calamity\" (Tier: 3) }
Allies in your Presence have 28(25-29)% increased Critical Hit Chance";
    let sceptre = parse_item(sceptre_raw).unwrap();
    let sc_rep = score_rare_item(&sceptre);
    let a_crit = sc_rep.breakdown.iter().find(|f| f.label.contains("Critical Hit Chance")).unwrap();
    let a_dmg = sc_rep.breakdown.iter().find(|f| f.label.contains("added Attack Physical")).unwrap();
    assert!(a_crit.points > 0 && a_dmg.points > 0, "Sceptre Allies Crit & Added Dmg must score > 0");

    let ws_raw = "\
Item Class: Waystones
Rarity: Rare
Steel Determination
Waystone (Tier 15)
--------
Item Level: 81
--------
{ Suffix Modifier \"of Flames\" (Tier: 1) }
Area has patches of Ignited Ground";
    let ws = parse_item(ws_raw).unwrap();
    let ws_rep = score_rare_item(&ws);
    let ign = ws_rep.breakdown.iter().find(|f| f.label.contains("Ignited Ground")).unwrap();
    assert!(ign.points < 0, "Ignited Ground on Waystone must apply penalty, got {}", ign.points);

    // 7. Currency/Omen Trade query omits conflicting category filter
    let omen = parse_item("Item Class: Omen\nRarity: Currency\nOmen of Amelioration\n--------\nStack Size: 1/10").unwrap();
    let (q, _) = crate::market::trade_api::build_trade2_query_with_options(&omen, vec![], vec![], 0.85, "available", false);
    assert_eq!(q["type"], "Omen of Amelioration");
    assert!(q["filters"]["type_filters"]["filters"].get("category").is_none());
}

#[test]
fn v018_calibrations_craft_phases_and_diff_fixes() {
    let empty_icons = std::collections::HashMap::new();
    let sample_prices = |name: &str| -> Option<f64> {
        match name {
            "Exalted Orb" => Some(1.0),
            "Armourer's Scrap" => Some(2.2),
            "Artificer's Orb" => Some(0.93),
            "Vaal Orb" => Some(5.5),
            _ => None,
        }
    };

    // 1. Body Armour T7 +119 HP (out of 250) scores Mid (not gold Top), and CRAFT phase hides Scraps/Sockets
    let body_raw = "\
Item Class: Body Armours
Rarity: Rare
Raging Saviour
Shadow Garb
--------
Evasion Rating: 240
Energy Shield: 85
--------
Item Level: 79
--------
{ Prefix Modifier \"Vigorous\" (Tier: 7) }
+119(110-129) to maximum Life
{ Suffix Modifier \"of the Storm\" (Tier: 2) }
+37(36-40)% to Lightning Resistance
{ Suffix Modifier \"of the Walrus\" (Tier: 4) }
+28(26-30)% to Cold Resistance
{ Suffix Modifier \"of Recharging\" (Tier: 3) }
19(16-20)% faster start of Energy Shield Recharge";
    let body = parse_item(body_raw).unwrap();
    let b_rep = score_rare_item(&body);
    let hp_f = b_rep.breakdown.iter().find(|f| f.label.contains("maximum Life")).unwrap();
    assert_eq!(hp_f.quality, RollQuality::Mid, "Body Armour T7 +119 HP must be Mid, got {:?}", hp_f.quality);
    if let Some(plan) = build_craft_plan(&body, Some(b_rep.score), &b_rep.breakdown, &sample_prices, &empty_icons, "en") {
        assert!(
            plan.primary.iter().all(|s| s.currency_id != "scrap" && s.currency_id != "artificer"),
            "CRAFT phase must not suggest Scraps or Artificer before open slots are filled"
        );
    }

    // 2. Physical Attack Life Leech T1 (9.36%) scores Good (never 0 pts Weak)
    let gloves_raw = "\
Item Class: Gloves
Rarity: Rare
Brimstone Grip
Carved Bracers
--------
Evasion Rating: 234 (augmented)
--------
Item Level: 81
--------
{ Prefix Modifier \"Flaring\" (Tier: 1) }
Adds 12(12-19) to 29(22-32) Physical Damage to Attacks
{ Prefix Modifier \"Vigorous\" (Tier: 3) }
+116(100-119) to maximum Life
{ Suffix Modifier \"of the Vampire\" (Tier: 1) }
Leech 9.36(9-9.9)% of Physical Attack Damage as Life";
    let gloves = parse_item(gloves_raw).unwrap();
    let g_rep = score_rare_item(&gloves);
    let leech_f = g_rep.breakdown.iter().find(|f| f.label.contains("Leech")).unwrap();
    assert!(leech_f.points >= 10, "T1 9.36% Life Leech must score Good/Top, got {}", leech_f.points);

    // 3. Single-resist endgame Helmet (522 EV, 118 HP, 28% Fire Res) caps <= 60 (DECENT, not VALUABLE)
    let helm_raw = "\
Item Class: Helmets
Rarity: Rare
Massive Ward
Peacock Hood
--------
Evasion Rating: 522 (augmented)
--------
Item Level: 81
--------
{ Prefix Modifier \"Vigorous\" (Tier: 4) }
+118(100-119) to maximum Life
{ Prefix Modifier \"Phantom\" (Tier: 2) }
87(80-99)% increased Evasion Rating
{ Prefix Modifier \"Deadly\" (Tier: 2) }
+389(350-420) to Accuracy Rating
{ Suffix Modifier \"of the Kiln\" (Tier: 4) }
+28(26-30)% to Fire Resistance
{ Suffix Modifier \"of the Genius\" (Tier: 4) }
+26(25-27) to Intelligence
{ Suffix Modifier \"of Deflection\" (Tier: 3) }
Gain Deflection Rating equal to 17(15-20)% of your Evasion Rating";
    let helm = parse_item(helm_raw).unwrap();
    let h_rep = score_rare_item(&helm);
    assert!(h_rep.score <= 60, "Single-resist 522 EV helmet must cap <= 60, got {}", h_rep.score);
    assert_ne!(h_rep.suggested_action, "sell");

    // 4. Wand with 0 open Suffixes and no +Skills must NOT produce Exalt step in CraftPlan
    let bricked_wand_raw = "\
Item Class: Wands
Rarity: Rare
Doom Sign
Withered Wand
--------
Item Level: 80
--------
{ Prefix Modifier \"Warlock's\" (Tier: 3) }
42(42-46)% more Spell Damage
{ Prefix Modifier \"Blue\" (Tier: 1) }
+150(150-164) to maximum Mana
{ Suffix Modifier \"of Valour\" (Tier: 3) }
Gain 47(41-53) Life per enemy killed
{ Suffix Modifier \"of the Hearth\" (Tier: 1) }
20(18-22)% increased Mana Regeneration Rate
15% increased Light Radius
{ Suffix Modifier \"of Splintering\" (Tier: 2) }
Spell Skills have a 10(10-15)% chance to fire 2 additional Projectiles";
    let b_wand = parse_item(bricked_wand_raw).unwrap();
    let bw_rep = score_rare_item(&b_wand);
    let bw_plan = build_craft_plan(&b_wand, Some(bw_rep.score), &bw_rep.breakdown, &sample_prices, &empty_icons, "ru");
    assert!(bw_plan.is_none(), "Wand with 0S and no +Skills must not suggest Exalt in CraftPlan");
    let regen_f = bw_rep.breakdown.iter().find(|f| f.label.contains("Mana Regeneration")).unwrap();
    assert_eq!(regen_f.quality, RollQuality::Mid, "Hybrid 20% Mana Regen must stay Mid");
    let splin_f = bw_rep.breakdown.iter().find(|f| f.label.contains("2 additional Projectiles")).unwrap();
    assert_eq!(splin_f.min_value, Some(10.0));
    assert_eq!(splin_f.max_value, Some(15.0));

    // 5. Wand with +3 Fire Spell Skills and 0P / 2S must NOT list +Spell Lvls in Suffix targets
    let good_wand_raw = "\
Item Class: Wands
Rarity: Rare
Hate Branch
Searing Wand
--------
Item Level: 80
--------
{ Prefix Modifier \"Pyromancer's\" (Tier: 2) }
+3 to Level of all Fire Spell Skills
{ Prefix Modifier \"Sparking\" (Tier: 2) }
Gain 26(25-30)% of Damage as Extra Lightning Damage
{ Prefix Modifier \"Spellweaver's\" (Tier: 3) }
21(20-24)% more Spell Damage
+34(30-40) to maximum Mana
{ Suffix Modifier \"of Valour\" (Tier: 1) }
Gain 82(75-84) Life per enemy killed";
    let g_wand = parse_item(good_wand_raw).unwrap();
    let gw_rep = score_rare_item(&g_wand);
    let gw_plan = build_craft_plan(&g_wand, Some(gw_rep.score), &gw_rep.breakdown, &sample_prices, &empty_icons, "en")
        .expect("good wand plan");
    let suf_step = gw_plan.primary.iter().find(|s| s.tag == "S").expect("suffix exalt");
    assert!(!suf_step.text.contains("+Spell Lvls"), "Wand Suffix must not list +Spell Lvls: {}", suf_step.text);

    // 6. Craft Diff: Thorns is NEVER a useful stat; T2 +260 Armour is NEVER called a dead/weak mod
    let mut hist = std::collections::VecDeque::new();
    let chest_before = parse_item("\
Класс предмета: Нательные доспехи
Редкость: Редкий
Вражеский покровитель
Доспех поединщика
--------
Броня: 418
--------
Уровень предмета: 80
--------
{ Префикс \"Вечный\" (Уровень: 1) }
+226(225-250) к максимуму здоровья
{ Суффикс \"тушения\" (Уровень: 2) }
51(51-55)% уменьшение длительности поджога на вас
{ Суффикс \"йети\" (Уровень: 5) }
+23(21-25)% к сопротивлению холоду
{ Суффикс \"магмы\" (Уровень: 2) }
+39(36-40)% к сопротивлению огню").unwrap();
    let cb_rep = score_rare_item(&chest_before);
    assert!(compute_craft_diff(&mut hist, &chest_before, Some(cb_rep.score), Some(&cb_rep.grade), &cb_rep.breakdown, 100).is_none());

    let chest_thorns = parse_item("\
Класс предмета: Нательные доспехи
Редкость: Редкий
Вражеский покровитель
Доспех поединщика
--------
Броня: 418
--------
Уровень предмета: 80
--------
{ Префикс \"Вечный\" (Уровень: 1) }
+226(225-250) к максимуму здоровья
{ Префикс \"Шипастый\" (Уровень: 4) }
От 32(30-40) до 53(50-60) физического урона шипами
{ Суффикс \"тушения\" (Уровень: 2) }
51(51-55)% уменьшение длительности поджога на вас
{ Суффикс \"йети\" (Уровень: 5) }
+23(21-25)% к сопротивлению холоду
{ Суффикс \"магмы\" (Уровень: 2) }
+39(36-40)% к сопротивлению огню").unwrap();
    let ct_rep = score_rare_item(&chest_thorns);
    let diff1 = compute_craft_diff(&mut hist, &chest_thorns, Some(ct_rep.score), Some(&ct_rep.grade), &ct_rep.breakdown, 110)
        .expect("thorns diff");
    assert_eq!(diff1.outcome, "miss");
    assert!(!diff1.summary_ru.contains("Нужный стат"), "Thorns must not say Нужный стат: {}", diff1.summary_ru);

    let chest_armour = parse_item("\
Класс предмета: Нательные доспехи
Редкость: Редкий
Вражеский покровитель
Доспех поединщика
--------
Броня: 678 (augmented)
--------
Уровень предмета: 80
--------
{ Префикс \"Вечный\" (Уровень: 1) }
+226(225-250) к максимуму здоровья
{ Префикс \"Шипастый\" (Уровень: 4) }
От 32(30-40) до 53(50-60) физического урона шипами
{ Префикс \"Укреплённый\" (Уровень: 2) }
+260(220-270) к броне
{ Суффикс \"тушения\" (Уровень: 2) }
51(51-55)% уменьшение длительности поджога на вас
{ Суффикс \"йети\" (Уровень: 5) }
+23(21-25)% к сопротивлению холоду
{ Суффикс \"магмы\" (Уровень: 2) }
+39(36-40)% к сопротивлению огню").unwrap();
    let ca_rep = score_rare_item(&chest_armour);
    let diff2 = compute_craft_diff(&mut hist, &chest_armour, Some(ca_rep.score), Some(&ca_rep.grade), &ca_rep.breakdown, 120)
        .expect("armour diff");
    assert!(!diff2.summary_ru.contains("слабый/мёртвый мод"), "T2 +260 Armour must not say dead mod: {}", diff2.summary_ru);
}

#[test]
fn v019_jewels_distorted_amulet_and_bricked_boots_fixes() {
    use crate::ai::{deterministic_fallback, VerdictAction};

    let sample_prices = |name: &str| -> Option<f64> {
        match name {
            "Exalted Orb" => Some(1.0),
            "Regal Orb" => Some(0.35),
            "Vaal Orb" => Some(0.5),
            _ => None,
        }
    };
    let empty_icons = std::collections::HashMap::new();

    // 1. Russian Normal Distorted Amulet with `{ Улучшение }` parses both Enchant mods & routes to CHECK TRADE
    let distorted_raw = "\
Класс предмета: Амулеты
Редкость: Обычный
Искажённый амулет
--------
Уровень предмета: 79
--------
{ Улучшение }
Активирует Гренадёр
{ Улучшение }
Активирует Мужество
--------
{ Собственное свойство }
-1 допустимых свойств-суффиксов";
    let distorted = parse_item(distorted_raw).unwrap();
    let enchants: Vec<&str> = distorted
        .mods
        .iter()
        .filter(|m| m.kind == ModKind::Enchant)
        .map(|m| m.text.as_str())
        .collect();
    assert_eq!(
        enchants,
        vec!["Активирует Гренадёр", "Активирует Мужество"],
        "RU {{ Улучшение }} mods must parse as ModKind::Enchant"
    );
    let distorted_verdict = deterministic_fallback(&distorted, None, 2.0, "ru");
    assert_eq!(distorted_verdict.action_label.as_deref(), Some("ПРОВЕРИТЬ"));
    assert_eq!(distorted_verdict.action, VerdictAction::Keep);
    let enchant_factors: Vec<_> = distorted_verdict
        .score_breakdown
        .iter()
        .filter(|f| f.affix_kind.as_deref() == Some("enchant"))
        .collect();
    assert_eq!(enchant_factors.len(), 2, "Both enchant allocates must appear in score_breakdown");

    // 2. Magic Emerald with 2 compatible strong mods (Projectile Dmg + Attack Speed) -> CRAFT + Regal Orb
    let magic_jewel_raw = "\
Класс предмета: Самоцветы
Редкость: Волшебный
Стрелковый Изумруд живости
--------
Уровень предмета: 76
--------
{ Префикс \"Стрелковый\" (Уровень: 1) — Урон }
11(8-12)% увеличение урона снарядов
{ Суффикс \"живости\" (Уровень: 1) — Атака, Скорость }
4(2-4)% повышение скорости атаки";
    let magic_jewel = parse_item(magic_jewel_raw).unwrap();
    let mj_rep = score_rare_item(&magic_jewel);
    assert!(
        mj_rep.score >= 46,
        "2-mod compatible Magic Emerald must score >= 46, got {}",
        mj_rep.score
    );
    let mj_verdict = deterministic_fallback(&magic_jewel, None, 2.0, "ru");
    assert_eq!(mj_verdict.action, VerdictAction::Craft);
    let mj_plan = build_craft_plan(
        &magic_jewel,
        Some(mj_rep.score),
        &mj_rep.breakdown,
        &sample_prices,
        &empty_icons,
        "ru",
    )
    .expect("2-mod Magic Emerald must suggest Regal Orb");
    assert!(
        mj_plan.primary.iter().any(|s| s.currency_id == "regal"),
        "Primary step must be Regal Orb"
    );

    // 3. Magic Emerald with Crit Dmg + % Evasion scores Evasion Good (>=10), and Parry Dmg stays Mid (4)
    let ev_jewel_raw = "\
Класс предмета: Самоцветы
Редкость: Волшебный
Уклончивый Изумруд мощи
--------
Уровень предмета: 76
--------
{ Префикс \"Уклончивый\" (Уровень: 1) }
17(15-20)% увеличение уклонения
{ Суффикс \"мощи\" (Уровень: 1) — Урон, Критический }
16(12-18)% увеличение бонуса к критическому урону";
    let ev_jewel = parse_item(ev_jewel_raw).unwrap();
    let ev_rep = score_rare_item(&ev_jewel);
    let ev_f = ev_rep
        .breakdown
        .iter()
        .find(|f| f.label.contains("уклонения"))
        .expect("evasion factor");
    assert!(
        ev_f.points >= 10,
        "17% Evasion on Jewel must score >= 10, got {}",
        ev_f.points
    );

    let parry_jewel_raw = "\
Класс предмета: Самоцветы
Редкость: Редкий
Дьявольская кровь
Изумруд
--------
Уровень предмета: 76
--------
{ Префикс \"Парирующий\" (Уровень: 1) }
16(12-18)% увеличение урона Парирования
{ Префикс \"Стрелковый\" (Уровень: 1) }
11(8-12)% увеличение урона снарядов";
    let parry_jewel = parse_item(parry_jewel_raw).unwrap();
    let pj_rep = score_rare_item(&parry_jewel);
    let parry_f = pj_rep
        .breakdown
        .iter()
        .find(|f| f.label.contains("Парирования"))
        .expect("parry factor");
    assert_eq!(parry_f.points, 4, "Niche Parry damage on Jewel must score 4 (Mid), not 18");
    assert_eq!(parry_f.quality, RollQuality::Mid);

    // 4. Mixed-archetype Jewel (Daggers + Traps + Minions) gets penalized and stays TRASH
    let mixed_jewel_raw = "\
Класс предмета: Самоцветы
Редкость: Редкий
Фениксовый блеск
Сапфир
--------
Уровень предмета: 76
--------
{ Префикс \"Летальный\" (Уровень: 1) }
10(9-12)% увеличение урона кинжалами
{ Префикс \"Западный\" (Уровень: 1) }
10(9-12)% увеличение урона от ловушек
{ Суффикс \"призыва\" (Уровень: 1) }
Приспешники имеют 4(2-4)% повышение скорости атаки и сотворения чар";
    let mixed_jewel = parse_item(mixed_jewel_raw).unwrap();
    let mix_rep = score_rare_item(&mixed_jewel);
    assert!(
        mix_rep.score < 48,
        "Mixed Daggers+Traps+Minions Jewel must stay TRASH (< 48), got {}",
        mix_rep.score
    );

    // 5. Endgame Boots (ilvl 76) with 0% MS and 0P / 1S -> hard capped <= 42 (TRASH), no CraftPlan
    let bricked_boots_raw = "\
Класс предмета: Сапоги
Редкость: Редкий
Холодные ботфорты
Пластинчатые поножи
--------
Броня: 350 (augmented)
--------
Уровень предмета: 76
--------
{ Префикс \"Массивный\" (Уровень: 2) }
+128(120-139) к максимуму здоровья
{ Префикс \"Укреплённый\" (Уровень: 2) }
+105(90-115) к броне
{ Префикс \"Тяжёлый\" (Уровень: 3) }
72(68-79)% повышение брони
{ Суффикс \"льда\" (Уровень: 2) }
+38(36-40)% к сопротивлению холоду
{ Суффикс \"магмы\" (Уровень: 2) }
+37(36-40)% к сопротивлению огню";
    let bricked_boots = parse_item(bricked_boots_raw).unwrap();
    assert_eq!(bricked_boots.open_prefixes, Some(0));
    let bb_rep = score_rare_item(&bricked_boots);
    assert!(
        bb_rep.score <= 42,
        "Endgame Boots with 0% MS and 0 open prefixes must cap <= 42, got {}",
        bb_rep.score
    );
    let bb_verdict = deterministic_fallback(&bricked_boots, None, 2.0, "ru");
    assert_eq!(bb_verdict.action, VerdictAction::Trash);
    assert!(
        build_craft_plan(&bricked_boots, Some(bb_rep.score), &bb_rep.breakdown, &sample_prices, &empty_icons, "ru")
            .is_none(),
        "0P no-MS Boots must not suggest CraftPlan"
    );

    // 6. Non-ES Armour Helmet with 0 Life, 0% ele res, 0P / 0S -> hard capped <= 42 (TRASH)
    let bricked_helm_raw = "\
Класс предмета: Шлемы
Редкость: Редкий
Рунное забрало
Большой шлем зачинщика
--------
Броня: 572 (augmented)
--------
Уровень предмета: 77
--------
{ Префикс \"Бугристый\" (Уровень: 5) — Броня }
50(43-55)% повышение брони
{ Префикс \"Охотничий\" (Уровень: 3) — Атака }
+329(237-346) к меткости
{ Префикс \"Царский\" (Уровень: 4) — Мана, Броня }
26(21-26)% повышение брони
+17(17-20) к максимуму маны
{ Суффикс \"ссыльного\" (Уровень: 3) — Хаос, Сопротивление }
+16(16-19)% к сопротивлению хаосу
{ Суффикс \"голиафа\" (Уровень: 3) — Характеристика }
+25(25-27) к силе
{ Суффикс \"виртуоза\" (Уровень: 2) — Характеристика }
+33(31-33) к интеллекту";
    let bricked_helm = parse_item(bricked_helm_raw).unwrap();
    let bh_rep = score_rare_item(&bricked_helm);
    assert!(
        bh_rep.score <= 42,
        "Non-ES Armour Helmet with 0 HP, 0 ele res, 0P must cap <= 42, got {}",
        bh_rep.score
    );

    // 7. RU Essences, Omens, and Soul Cores translate cleanly to canonical EN market names (for poe.ninja Exchange lookup)
    let ru_essence = parse_item(
        "Класс предмета: Валюта\nРедкость: Валюта\nСовершенная сущность пламени\n--------\nРазмер стопки: 1/10",
    )
    .unwrap();
    assert_eq!(ru_essence.canonical_lookup_name, "Perfect Essence of Flames");
    let ru_omen = parse_item(
        "Класс предмета: Предзнаменование\nРедкость: Валюта\nПредзнаменование оттачивания\n--------\nРазмер стопки: 1/10",
    )
    .unwrap();
    assert_eq!(ru_omen.canonical_lookup_name, "Omen of Whittling");

    // 8. Ring Cast vs Attack anti-synergy ("Неземная петля" must not hit 100/100 Rank S) + Craft Log session recording
    let ring_before = parse_item("\
Класс предмета: Кольца
Редкость: Редкий
Неземная петля
Жемчужное кольцо
--------
Уровень предмета: 81
--------
{ Собственное свойство — Чародейский, Скорость }
10(7-10)% повышение скорости сотворения чар
--------
{ Префикс \"Выносливый\" (Уровень: 1) — Здоровье }
+121(120-129) к максимуму здоровья
{ Префикс \"Фантомный\" (Уровень: 1) — Уклонение }
+224(200-235) к уклонению
{ Суффикс \"моторики\" (Уровень: 4) — Чародейский, Скорость }
14(13-16)% повышение скорости сотворения чар
{ Суффикс \"виртуоза\" (Уровень: 1) — Характеристика }
+32(31-33) к интеллекту
{ Суффикс \"грозы\" (Уровень: 4) — Стихийный, Молния, Сопротивление }
+26(26-30)% к сопротивлению молнии").unwrap();
    let ring_after = parse_item("\
Класс предмета: Кольца
Редкость: Редкий
Неземная петля
Жемчужное кольцо
--------
Уровень предмета: 81
--------
{ Собственное свойство — Чародейский, Скорость }
10(7-10)% повышение скорости сотворения чар
--------
{ Префикс \"Выносливый\" (Уровень: 1) — Здоровье }
+121(120-129) к максимуму здоровья
{ Префикс \"Фантомный\" (Уровень: 1) — Уклонение }
+224(200-235) к уклонению
{ Префикс \"Обжигающий\" (Уровень: 4) — Урон, Стихийный, Огонь, Атака }
Добавляет от 12(10-14) до 24(20-26) урона от огня к атакам
{ Суффикс \"моторики\" (Уровень: 4) — Чародейский, Скорость }
14(13-16)% повышение скорости сотворения чар
{ Суффикс \"виртуоза\" (Уровень: 1) — Характеристика }
+32(31-33) к интеллекту
{ Суффикс \"грозы\" (Уровень: 4) — Стихийный, Молния, Сопротивление }
+26(26-30)% к сопротивлению молнии").unwrap();
    let r_after_rep = score_rare_item(&ring_after);
    assert!(
        r_after_rep.score <= 78,
        "Ring with Cast Speed + Flat Attack Fire clash must cap <= 78, got {}",
        r_after_rep.score
    );
    assert!(
        r_after_rep
            .breakdown
            .iter()
            .any(|f| f.quality == RollQuality::Penalty && f.label.contains("атаки и чары")),
        "Mixed Attack & Caster penalty factor must appear on conflicting ring"
    );

    let mut snap_hist = std::collections::VecDeque::new();
    let mut sess_log = std::collections::VecDeque::new();
    let rb_rep = score_rare_item(&ring_before);
    assert!(compute_craft_diff(&mut snap_hist, &ring_before, Some(rb_rep.score), Some(&rb_rep.grade), &rb_rep.breakdown, 1000).is_none());
    let r_diff = compute_craft_diff(&mut snap_hist, &ring_after, Some(r_after_rep.score), Some(&r_after_rep.grade), &r_after_rep.breakdown, 1020)
        .expect("ring craft diff");
    let steps = record_craft_session_step(
        &mut sess_log,
        &ring_after,
        &r_diff,
        &r_after_rep.breakdown,
        &empty_icons,
        1020,
    );
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].orb_id, "exalt");
    assert_eq!(steps[0].added_factors.len(), 1);
    assert_eq!(sess_log.len(), 1);
    assert_eq!(sess_log[0].item_name, "Неземная петля");

    // 9. Single-res Helmet with modest 16% IIR ("Рунный стражник") and no-+Skills Quiver ("Племенной вертел")
    // must NOT inflate into VALUABLE / Rank A (both are 1 ex on live Trade).
    let single_res_helm = parse_item("\
Класс предмета: Шлемы
Редкость: Редкий
Рунный стражник
Шлем героя
--------
Броня: 248 (augmented)
Уклонение: 225 (augmented)
--------
Уровень предмета: 81
--------
{ Префикс \"Массивный\" (Уровень: 5) — Здоровье }
+97(90-99) к максимуму здоровья
{ Префикс \"Сизый\" (Уровень: 1) — Мана }
+132(125-149) к максимуму маны
{ Префикс \"Крылатый\" (Уровень: 5) — Броня, Уклонение }
47(43-55)% повышение брони и уклонения
{ Суффикс \"сокровищ\" (Уровень: 1) — Выпадение }
16(15-19)% повышение редкости найденных предметов
{ Суффикс \"моржа\" (Уровень: 4) — Стихийный, Холод, Сопротивление }
+29(26-30)% к сопротивлению холоду
{ Суффикс \"ученика\" (Уровень: 6) — Характеристика }
+18(17-19) к интеллекту").unwrap();
    let srh_rep = score_rare_item(&single_res_helm);
    assert!(
        srh_rep.score <= 60,
        "Single-res Helmet with 16% IIR and low defences must cap <= 60 (Rank B), got {}",
        srh_rep.score
    );

    let no_skill_quiver = parse_item("\
Класс предмета: Колчаны
Редкость: Редкий
Племенной вертел
Колчан огненных стрел
--------
Уровень предмета: 80
--------
{ Префикс \"Пронзающий\" (Уровень: 3) — Урон }
31(31-35)% увеличение урона умениями лука
{ Префикс \"Искрящийся\" (Уровень: 4) — Урон, Стихийный, Молния, Атака }
Добавляет от 1(1-4) до 30(28-38) урона от молнии к атакам
{ Префикс \"Ветреный\" (Уровень: 2) — Скорость }
32(30-35)% повышение скорости снарядов
{ Суффикс \"леопарда\" (Уровень: 4) — Характеристика }
+21(20-24) к ловкости
{ Суффикс \"меткости\" (Уровень: 4) — Атака, Критический }
23(20-25)% повышение шанса критического удара атаками
{ Суффикс \"вытягивания\" (Уровень: 6) — Мана }
Дарует 2(2-4) маны за каждого убитого врага").unwrap();
    let nsq_rep = score_rare_item(&no_skill_quiver);
    assert!(
        nsq_rep.score <= 62,
        "Endgame Quiver without +Skills and <3 Top rolls must cap <= 62 (Rank B), got {}",
        nsq_rep.score
    );

    // 10. Low-MS endgame Boots (15% MS, 0P), low-def 0P Shield ("Ужасная скала"), and 501 tDPS Bow ("Ужасный гром")
    let low_ms_boots = parse_item("\
Класс предмета: Сапоги
Редкость: Редкий
Почётные копыта
Сапоги верного
--------
Броня: 180 (augmented)
Энергетический щит: 65 (augmented)
--------
Уровень предмета: 80
--------
{ Префикс \"Крылатый\" (Уровень: 2) — Броня, Энергетический щит }
34(31-38)% повышение брони и энергетического щита
+69(60-75) к порогу оглушения
{ Префикс \"Выносливый\" (Уровень: 1) — Здоровье }
+148(140-159) к максимуму здоровья
{ Префикс \"Проворный\" (Уровень: 5) — Скорость }
15(15-15)% повышение скорости передвижения
{ Суффикс \"стойкости\" (Уровень: 1) }
+342(300-360) к порогу оглушения
{ Суффикс \"льда\" (Уровень: 2) — Стихийный, Холод, Сопротивление }
+39(36-40)% к сопротивлению холоду
{ Суффикс \"шквала\" (Уровень: 6) — Стихийный, Молния, Сопротивление }
+20(16-20)% к сопротивлению молнии").unwrap();
    let lmb_rep = score_rare_item(&low_ms_boots);
    assert!(
        lmb_rep.score <= 56,
        "Endgame 15% MS Boots with 0P must cap <= 56 (Rank B), got {}",
        lmb_rep.score
    );

    let low_def_shield = parse_item("\
Класс предмета: Гербовые щиты
Редкость: Редкий
Ужасная скала
Гербовый щит ваал
--------
Броня: 190 (augmented)
Энергетический щит: 65 (augmented)
--------
Уровень предмета: 81
--------
{ Префикс \"Выносливый\" (Уровень: 3) — Здоровье }
+142(140-159) к максимуму здоровья
{ Префикс \"Малый\" (Уровень: 6) — Броня, Энергетический щит }
+17(15-20) к броне
+11(10-14) к максимуму энергетического щита
{ Префикс \"Твёрдый\" (Уровень: 5) — Броня, Энергетический щит }
18(15-22)% повышение брони и энергетического щита
+21(18-25) к порогу оглушения
{ Суффикс \"грозы\" (Уровень: 3) — Стихийный, Молния, Сопротивление }
+32(31-35)% к сопротивлению молнии
{ Суффикс \"льда\" (Уровень: 2) — Стихийный, Холод, Сопротивление }
+36(36-40)% к сопротивлению холоду
{ Суффикс \"магмы\" (Уровень: 2) — Стихийный, Огонь, Сопротивление }
+37(36-40)% к сопротивлению огню").unwrap();
    let lds_rep = score_rare_item(&low_def_shield);
    assert!(
        lds_rep.score <= 62,
        "Low-def 0P Shield without Block/+Skills must cap <= 62 (Rank B), got {}",
        lds_rep.score
    );

    let endgame_bow = parse_item("\
Класс предмета: Луки
Редкость: Редкий
Ужасный гром
Короткий лук из железного дерева
--------
Качество: +20% (augmented)
Физический урон: 214-392 (augmented)
Урон от молнии: 4-63 (lightning)
Шанс крит. попадания: 5.00%
Атак в секунду: 1.49 (augmented)
--------
Уровень предмета: 74
--------
20% увеличение физического урона (rune)
Атаки луками выпускают дополнительную стрелу (rune)
--------
{ Префикс \"Жестокий\" (Уровень: 3) — Урон, Физический, Атака }
150(135-154)% увеличение физического урона
{ Префикс \"Громовой\" (Уровень: 5) — Урон, Стихийный, Молния, Атака }
Добавляет от 4(1-4) до 63(63-82) урона от молнии
{ Префикс \"Сокрушающий\" (Уровень: 2) — Урон, Физический, Атака }
Добавляет от 25(21-31) до 45(36-53) физического урона
{ Расколотое Суффикс \"славы\" (Уровень: 2) — Здоровье }
Дарует 62(54-68) здоровья за каждого убитого врага
{ Суффикс \"признания\" (Уровень: 1) — Атака, Скорость }
19(17-19)% повышение скорости атаки
{ Очернённое Суффикс \"Уламана\" (Уровень: 1) }
Атаки снарядами с 11(10-18)% шансом могут выпустить два дополнительных снаряда при передвижении").unwrap();
    let eb_rep = score_rare_item(&endgame_bow);
    assert!(
        eb_rep.score >= 76,
        "501 tDPS (451 pDPS) Bow with T1 AS + Ulaman must score >= 76 (Rank A, VALUABLE), got {}",
        eb_rep.score
    );

    // 11. Sceptre without +Minion Skills and modest Spirit 143 ("Колючий разрушитель") must not inflate
    // into Rank S (92/100) from Mana + Strength + Mana Regen.
    let no_skill_sceptre = parse_item("\
Класс предмета: Скипетры
Редкость: Редкий
Колючий разрушитель
Скипетр предвестия
--------
Дух: 143 (augmented)
--------
Уровень предмета: 80
--------
Дарует умение: Злость 18 уровня
--------
{ Префикс \"Маркизский\" (Уровень: 5) }
43(39-44)% увеличение духа
{ Префикс \"Сизый\" (Уровень: 2) — Мана }
+148(125-149) к максимуму маны
{ Префикс \"Провоцирующий\" (Уровень: 5) — Урон }
Союзники в вашем присутствии наносят увеличенный на 63(55-64)% урон
{ Суффикс \"титана\" (Уровень: 1) — Характеристика }
+32(31-33) к силе
{ Суффикс \"блаженства\" (Уровень: 3) — Мана }
49(40-49)% повышение скорости регенерации маны
{ Суффикс \"бедствия\" (Уровень: 3) — Критический }
Союзники в вашем присутствии имеют 27(25-29)% увеличение шанса критического удара").unwrap();
    let nss_rep = score_rare_item(&no_skill_sceptre);
    assert!(
        nss_rep.score <= 62,
        "Sceptre without +Minion Skills and Spirit 143 must cap <= 62 (Rank B), got {}",
        nss_rep.score
    );
    let str_f = nss_rep.breakdown.iter().find(|f| f.label.contains("силе")).unwrap();
    assert_eq!(str_f.quality, RollQuality::Mid, "Strength on Sceptre must not be Top/Good");

    // 12. 2H Staff without +Spell Skills ("Орлиная сердцевина") caps <= 60 (not Rank S 90),
    // and 0-HP AR/EV +2 Minion Helmet ("Гипнотическая звезда") caps <= 62 (not Rank A 75).
    let no_skill_staff = parse_item("\
Класс предмета: Посохи
Редкость: Редкий
Орлиная сердцевина
Пожинающий посох
--------
Уровень предмета: 81
--------
{ Префикс \"Безумный\" (Уровень: 7) — Мана }
+122(115-135) к максимуму маны
{ Префикс \"Грозовой\" (Уровень: 3) — Молния }
Наносит 47(45-50)% урона в виде дополнительного урона от молнии
{ Префикс \"Морозный\" (Уровень: 4) — Холод }
Наносит 41(40-44)% урона в виде дополнительного урона от холода
{ Суффикс \"лёгкости\" (Уровень: 3) }
25(20-25)% снижение требований к характеристикам
{ Суффикс \"моторики\" (Уровень: 4) — Скорость }
30(28-33)% повышение скорости сотворения чар
{ Суффикс \"очага\" (Уровень: 1) — Мана }
19(18-22)% повышение скорости регенерации маны
15% увеличение радиуса обзора").unwrap();
    let staff_rep = score_rare_item(&no_skill_staff);
    assert!(
        staff_rep.score <= 60,
        "2H Staff without +Spell Skills must cap <= 60 (Rank B), got {}",
        staff_rep.score
    );

    let zero_hp_minion_helm = parse_item("\
Класс предмета: Шлемы
Редкость: Редкий
Гипнотическая звезда
Шлем героя
--------
Броня: 450 (augmented)
Уклонение: 400 (augmented)
--------
Уровень предмета: 80
--------
{ Префикс \"Крылатый\" (Уровень: 1) — Броня, Уклонение }
93(90-100)% повышение брони и уклонения
{ Префикс \"Укреплённый\" (Уровень: 1) — Броня, Уклонение }
+88(80-95) к броне
+79(75-90) к уклонению
{ Префикс \"Сизый\" (Уровень: 3) — Мана }
+100(95-115) к максимуму маны
{ Суффикс \"призыва\" (Уровень: 1) }
+2 к уровню всех камней умений приспешников
{ Суффикс \"магмы\" (Уровень: 3) — Стихийный, Огонь, Сопротивление }
+32(31-35)% к сопротивлению огню
{ Суффикс \"виртуоза\" (Уровень: 4) — Характеристика }
+27(25-27) к интеллекту").unwrap();
    let zmh_rep = score_rare_item(&zero_hp_minion_helm);
    assert!(
        zmh_rep.score <= 62,
        "0-HP AR/EV Helmet with 1 resist and 0P must cap <= 62 even with +2 Minion Skills, got {}",
        zmh_rep.score
    );
}

#[test]
fn magic_craft_bases_require_elite_anchor_or_clean_synergy() {
    let no_price = |_: &str| None;
    let empty_icons = std::collections::HashMap::new();

    // 1. Weak Magic Dueling Wand (T8 Mana + T5 35% Spell Crit) -> TRASH, no craft plan, crit is Mid (not Top)
    let weak_wand = parse_item("\
Класс предмета: Жезлы
Редкость: Волшебный
Бирюзовый Дуэльный жезл погрома
--------
Уровень предмета: 78
--------
Дарует умение: Чароплёт 17 уровня
--------
{ Префикс \"Бирюзовый\" (Уровень: 8) — Мана }
+51(35-54) к максимуму маны
{ Суффикс \"погрома\" (Уровень: 5) — Чародейский, Критический }
35(34-39)% повышение шанса критического удара для чар").unwrap();
    let ww_rep = score_rare_item(&weak_wand);
    assert_eq!(ww_rep.suggested_action, "trash");
    assert!(
        ww_rep.score <= 20,
        "Weak T8+T5 Magic Wand must score <= 20, got {}",
        ww_rep.score
    );
    let crit_f = ww_rep
        .breakdown
        .iter()
        .find(|f| f.label.contains("критического"))
        .unwrap();
    assert_eq!(crit_f.quality, RollQuality::Mid, "T5 35% Wand spell crit must be Mid, not Top");
    assert!(build_craft_plan(&weak_wand, Some(ww_rep.score), &ww_rep.breakdown, &no_price, &empty_icons, "ru").is_none());

    // 2. Elite Magic Dueling Wand (ilvl 81, T1 +5 Lightning Spell Skills + T8 Mana) -> CRAFT with Greater Essence
    let elite_wand = parse_item("\
Класс предмета: Жезлы
Редкость: Волшебный
Бирюзовый Дуэльный жезл бурь
--------
Уровень предмета: 81
--------
{ Префикс \"Бирюзовый\" (Уровень: 8) — Мана }
+51(35-54) к максимуму маны
{ Суффикс \"бурь\" (Уровень: 1) }
+5 к уровню всех умений чар молнии").unwrap();
    let ew_rep = score_rare_item(&elite_wand);
    assert_eq!(ew_rep.suggested_action, "craft");
    assert!(ew_rep.score >= 50);
    let ew_plan = build_craft_plan(&elite_wand, Some(ew_rep.score), &ew_rep.breakdown, &no_price, &empty_icons, "ru")
        .expect("elite magic wand craft plan");
    assert!(ew_plan.primary.iter().any(|s| s.currency_id == "essence"));
    assert!(!ew_plan.primary.iter().any(|s| s.currency_id == "augment"));

    // 3. Elite 1-mod Magic Boots (ilvl 80, T1 35% MS) -> CRAFT with Augment FIRST, then Greater Essence
    let ms_boots = parse_item("\
Класс предмета: Сапоги
Редкость: Волшебный
Спринтерские сапоги
--------
Уровень предмета: 80
--------
{ Префикс \"Спринтерские\" (Уровень: 1) — Скорость }
35% повышение скорости передвижения").unwrap();
    let mb_rep = score_rare_item(&ms_boots);
    assert_eq!(mb_rep.suggested_action, "craft");
    assert!(mb_rep.score >= 50);
    let mb_plan = build_craft_plan(&ms_boots, Some(mb_rep.score), &mb_rep.breakdown, &no_price, &empty_icons, "ru")
        .expect("magic 35ms boots craft plan");
    assert_eq!(mb_plan.primary[0].currency_id, "augment");
    assert_eq!(mb_plan.primary[1].currency_id, "essence");

    // 4. Ordinary 2-mod Magic Ring (T1 Life + dead T8 Accuracy) -> TRASH (no false craft spam)
    let dead_ring = parse_item("\
Класс предмета: Кольца
Редкость: Волшебный
Оживляющее кольцо точности
--------
Уровень предмета: 80
--------
{ Префикс \"Оживляющее\" (Уровень: 1) — Здоровье }
+115(100-119) к максимуму здоровья
{ Суффикс \"точности\" (Уровень: 8) — Атака }
+25(20-30) к меткости").unwrap();
    let dr_rep = score_rare_item(&dead_ring);
    assert_eq!(dr_rep.suggested_action, "trash");

    // 5. Clean 2-mod Synergy Magic Ring (T1 Life + T2 Fire Res) -> CRAFT
    let clean_ring = parse_item("\
Класс предмета: Кольца
Редкость: Волшебный
Оживляющее кольцо магмы
--------
Уровень предмета: 80
--------
{ Префикс \"Оживляющее\" (Уровень: 1) — Здоровье }
+115(100-119) к максимуму здоровья
{ Суффикс \"магмы\" (Уровень: 2) — Стихийный, Огонь, Сопротивление }
+38(36-40)% к сопротивлению огню").unwrap();
    let cr_rep = score_rare_item(&clean_ring);
    assert_eq!(cr_rep.suggested_action, "craft");
    assert!(cr_rep.score >= 50);

    // 6. Dual T1 Top Magic ilvl 82 Ring (T1 18% IIR +15 + T1 +33 Dex +15) -> CRAFT
    let dual_t1_ring = parse_item("\
Класс предмета: Кольца
Редкость: Волшебный
Диковинное Кольцо с топазом фантома
--------
Уровень предмета: 82
--------
{ Собственное свойство — Стихийный, Молния, Сопротивление }
+23(20-30)% к сопротивлению молнии
--------
{ Префикс \"Диковинное\" (Уровень: 1) — Выпадение }
18(16-19)% повышение редкости найденных предметов
{ Суффикс \"фантома\" (Уровень: 1) — Характеристика }
+33(31-33) к ловкости").unwrap();
    let dt1_rep = score_rare_item(&dual_t1_ring);
    assert_eq!(dt1_rep.suggested_action, "craft");
    assert!(dt1_rep.score >= 50);
}

#[test]
fn ring_and_amulet_log_audit_calibrations() {
    // 1. Духовный кастет: 0-Life/0-Mana dual-IIR Prismatic Ring (~17 ex on Trade) -> Rank A (<= 82),
    //    and 8% prefix IIR scores Mid (+5) instead of Weak (0) so slamming 2nd IIR isn't called "Miss".
    let dual_iir_ring = parse_item("\
Класс предмета: Кольца
Редкость: Редкий
Духовный кастет
Радужное кольцо
--------
Уровень предмета: 80
--------
{ Собственное свойство — Стихийный, Сопротивление }
+7(7-10)% к сопротивлению всем стихиям
--------
{ Префикс \"Искрящийся\" (Уровень: 2) — Урон, Стихийный, Молния }
34(31-35)% увеличение урона от молнии
{ Префикс \"Морозный\" (Уровень: 4) — Урон, Стихийный, Холод, Атака }
Добавляет от 13(10-14) до 21(18-24) урона от холода к атакам
{ Префикс \"Драконий\" (Уровень: 3) — Выпадение }
8(7-10)% повышение редкости найденных предметов
{ Суффикс \"раскопок\" (Уровень: 1) — Выпадение }
18(15-18)% повышение редкости найденных предметов
{ Суффикс \"радуги\" (Уровень: 2) — Стихийный, Сопротивление }
+13(12-14)% к сопротивлению всем стихиям
{ Суффикс \"грозы\" (Уровень: 4) — Стихийный, Молния, Сопротивление }
+30(26-30)% к сопротивлению молнии").unwrap();
    let dir_rep = score_rare_item(&dual_iir_ring);
    assert!(
        (68..=82).contains(&dir_rep.score),
        "0-Life/0-Mana ~17ex Prismatic Ring should score Rank A (68..=82), got {}",
        dir_rep.score
    );
    let iir8 = dir_rep
        .breakdown
        .iter()
        .find(|f| f.label.starts_with("8% повышение редкости"))
        .unwrap();
    assert!(iir8.points >= 5, "8% IIR prefix must score >= 5 Mid, got {}", iir8.points);

    // 2. Громадные объятия: 0P/0S Amulet with 0 +Skills, 0 Spirit, 0 Life, 0% Res (1 ex on Trade) -> Rank B <= 58
    let no_core_amulet = parse_item("\
Класс предмета: Амулеты
Редкость: Редкий
Громадные объятия
Золотой амулет
--------
Уровень предмета: 80
--------
{ Префикс \"Тщательный\" (Уровень: 4) — Атака }
+152(124-179) к меткости
{ Префикс \"Спектральный\" (Уровень: 3) — Уклонение }
34(33-38)% увеличение уклонения
{ Префикс \"Сияющий\" (Уровень: 1) — Энергетический щит }
46(45-50)% увеличение максимума энергетического щита
{ Суффикс \"быстроты\" (Уровень: 1) — Чародейский, Скорость }
23(21-24)% повышение скорости сотворения чар
{ Суффикс \"галактики\" (Уровень: 4) — Характеристика }
+18(17-18) ко всем характеристикам
{ Суффикс \"блаженства\" (Уровень: 2) — Мана }
54(50-59)% повышение скорости регенерации маны").unwrap();
    let nca_rep = score_rare_item(&no_core_amulet);
    assert!(
        nca_rep.score <= 58,
        "0P/0S Amulet with 0 Skills/Spirit/Life/Res (1 ex on Trade) must cap <= 58, got {}",
        nca_rep.score
    );

    // 3. Колючее око: finished 0P/0S 0-Life mixed Cast+Attack low-res Ring -> TRASH (<= 46)
    let mixed_ring = parse_item("\
Класс предмета: Кольца
Редкость: Редкий
Колючее око
Кольцо с аметистом
--------
Уровень предмета: 80
--------
{ Собственное свойство — Хаос, Сопротивление }
+10(7-13)% к сопротивлению хаосу
--------
{ Префикс \"Пылающий\" (Уровень: 3) — Урон, Стихийный, Огонь, Атака }
Добавляет от 16(15-21) до 29(26-36) урона от огня к атакам
{ Префикс \"Острый\" (Уровень: 6) — Урон, Физический, Атака }
Добавляет от 5(5-7) до 9(8-11) физического урона к атакам
{ Префикс \"Призрачный\" (Уровень: 5) — Уклонение }
+100(86-114) к уклонению
{ Суффикс \"быстроты\" (Уровень: 3) — Чародейский, Скорость }
16(15-17)% повышение скорости сотворения чар
{ Суффикс \"радуги\" (Уровень: 3) — Стихийный, Сопротивление }
+11(9-11)% к сопротивлению всем стихиям
{ Суффикс \"жадности\" (Уровень: 2) — Мана }
Дарует 19(17-22) маны за каждого убитого врага").unwrap();
    let mr_rep = score_rare_item(&mixed_ring);
    assert!(
        mr_rep.score <= 46 && mr_rep.suggested_action == "trash",
        "Finished 0-Life mixed Cast+Attack low-res ring must be TRASH (<= 46), got {} ({})",
        mr_rep.score,
        mr_rep.suggested_action
    );

    // 4. Химерический захват: conflicting % Fire + % Cold on Pearl Ring must not double-count to 82 before Exalt,
    //    and hitting 10% Cast Speed on the last Suffix must INCREASE score instead of crashing to 46 TRASH.
    let pearl_before = parse_item("\
Класс предмета: Кольца
Редкость: Редкий
Химерический захват
Жемчужное кольцо
--------
Уровень предмета: 79
--------
{ Собственное свойство — Чародейский, Скорость }
8(7-10)% повышение скорости сотворения чар
--------
{ Префикс \"Пылающий\" (Уровень: 1) — Урон, Стихийный, Огонь }
40(36-40)% увеличение урона от огня
{ Префикс \"Ледяной\" (Уровень: 3) — Урон, Стихийный, Холод }
25(25-30)% увеличение урона от холода
{ Префикс \"Морозный\" (Уровень: 4) — Урон, Стихийный, Холод, Атака }
Добавляет от 12(10-14) до 19(18-24) урона от холода к атакам
{ Суффикс \"голиафа\" (Уровень: 2) — Характеристика }
+30(28-30) к силе
{ Суффикс \"печи\" (Уровень: 4) — Стихийный, Огонь, Сопротивление }
+29(26-30)% к сопротивлению огню").unwrap();
    let pearl_after = parse_item("\
Класс предмета: Кольца
Редкость: Редкий
Химерический захват
Жемчужное кольцо
--------
Уровень предмета: 79
--------
{ Собственное свойство — Чародейский, Скорость }
8(7-10)% повышение скорости сотворения чар
--------
{ Префикс \"Пылающий\" (Уровень: 1) — Урон, Стихийный, Огонь }
40(36-40)% увеличение урона от огня
{ Префикс \"Ледяной\" (Уровень: 3) — Урон, Стихийный, Холод }
25(25-30)% увеличение урона от холода
{ Префикс \"Морозный\" (Уровень: 4) — Урон, Стихийный, Холод, Атака }
Добавляет от 12(10-14) до 19(18-24) урона от холода к атакам
{ Суффикс \"голиафа\" (Уровень: 2) — Характеристика }
+30(28-30) к силе
{ Суффикс \"печи\" (Уровень: 4) — Стихийный, Огонь, Сопротивление }
+29(26-30)% к сопротивлению огню
{ Суффикс \"быстроты\" (Уровень: 5) — Чародейский, Скорость }
10(9-12)% повышение скорости сотворения чар").unwrap();
    let pb_rep = score_rare_item(&pearl_before);
    let pa_rep = score_rare_item(&pearl_after);
    assert!(
        pb_rep.score <= 68,
        "Dual conflicting ele% Pearl Ring before Exalt must not inflate to 82, got {}",
        pb_rep.score
    );
    assert!(
        pa_rep.score > pb_rep.score && pa_rep.score >= 58,
        "Hitting Cast Speed on Pearl Ring must raise score instead of crashing to 46: before={}, after={}",
        pb_rep.score,
        pa_rep.score
    );

    // 5. Душевный сосуд: Sapphire Jewel with 11% Ele + 9% Spell + 12% ES Ailment Threshold + dead 0-pt Shadow HP
    //    must NOT trigger archetype clash (Trade ~10-17.5 ex); must score >= 48 (Rank B, not 21 TRASH).
    let sapphire_jewel = parse_item("\
Класс предмета: Самоцветы
Редкость: Редкий
Душевный сосуд
Сапфир
--------
Уровень предмета: 80
--------
{ Префикс \"Стихийный\" (Уровень: 1) — Урон, Стихийный }
11(8-12)% увеличение урона от стихий
{ Префикс \"Чародейский\" (Уровень: 1) — Урон, Чародейский }
9(8-12)% увеличение урона от чар
{ Суффикс \"стойкости\" (Уровень: 1) — Энергетический щит }
Добавляет 12(8-12)% от максимума энергетического щита к вашему порогу состояний
{ Суффикс \"теней\" (Уровень: 1) — Здоровье }
11(10-15)% увеличение максимума здоровья теней").unwrap();
    let sj_rep = score_rare_item(&sapphire_jewel);
    assert!(
        sj_rep.score >= 48 && sj_rep.suggested_action != "trash",
        "Synergistic Ele+Spell+ES Sapphire with 0-pt dead 4th mod must not trigger clash, got {} ({})",
        sj_rep.score,
        sj_rep.suggested_action
    );

    // 6. Нежелающая шкура: low-ES (211 ES) 0P Body Armour with 49% res and T6 +39 Spirit (1 ex on 10k lots)
    //    must cap at Rank B <= 60 (not 68 Rank A VALUABLE).
    let low_es_body = parse_item("\
Класс предмета: Нательные доспехи
Редкость: Редкий
Нежелающая шкура
Оперённое одеяние
--------
Энергетический щит: 211 (augmented)
--------
Уровень предмета: 80
--------
{ Префикс \"Живучий\" (Уровень: 2) — Здоровье }
+217(200-224) к максимуму здоровья
{ Префикс \"Графский\" (Уровень: 6) }
+39(35-40) к духу
{ Префикс \"Сияющий\" (Уровень: 4) — Энергетический щит }
25(20-28)% увеличение энергетического щита
+16(14-18) к максимуму энергетического щита
{ Суффикс \"льда\" (Уровень: 3) — Стихийный, Холод, Сопротивление }
+33(31-35)% к сопротивлению холоду
{ Суффикс \"виртуоза\" (Уровень: 2) — Характеристика }
+28(28-30) к интеллекту
{ Суффикс \"огня\" (Уровень: 6) — Стихийный, Огонь, Сопротивление }
+16(16-20)% к сопротивлению огню").unwrap();
    let leb_rep = score_rare_item(&low_es_body);
    assert!(
        leb_rep.score <= 60,
        "211 ES 0P robe with 49% res and +39 Spirit (1 ex on Trade) must cap <= 60, got {}",
        leb_rep.score
    );
}

#[test]
fn deep_review_regressions_craft_sessions_magic_ctrlc_locale_and_staff() {
    use std::collections::{HashMap, VecDeque};

    // 1. Two distinct Rare items with identical base_type + ilvl must NEVER merge into one craft session
    let ring_a = parse_item("\
Item Class: Rings
Rarity: Rare
Alpha Band
Amethyst Ring
--------
Item Level: 82
--------
+80 to maximum Life").unwrap();
    let ring_b = parse_item("\
Item Class: Rings
Rarity: Rare
Beta Band
Amethyst Ring
--------
Item Level: 82
--------
+80 to maximum Life").unwrap();
    let fake_diff = CraftDiff {
        prev_score: 50,
        cur_score: 60,
        score_delta: 10,
        prev_grade: "B".into(),
        cur_grade: "B".into(),
        outcome: "win".into(),
        summary_en: "Score 50 -> 60 (+10) · Nice roll!".into(),
        summary_ru: "Оценка 50 -> 60 (+10) · Удачный прок!".into(),
        added_mods: vec!["+35% to Fire Resistance".into()],
        removed_mods: vec![],
        changed_mods: vec![],
        became_corrupted: false,
        sockets_delta: 0,
        orb_id: "exalt".into(),
        orb_name_en: "Exalted Orb".into(),
        orb_name_ru: "Сфера возвышения".into(),
    };
    let mut sessions: VecDeque<CraftSessionLog> = VecDeque::new();
    let icons: HashMap<String, String> = HashMap::new();
    record_craft_session_step(&mut sessions, &ring_a, &fake_diff, &[], &icons, 1000);
    record_craft_session_step(&mut sessions, &ring_b, &fake_diff, &[], &icons, 1005);
    assert_eq!(sessions.len(), 2, "Distinct Rares with same base/ilvl must stay in separate sessions");

    // 2. Exceeding 12 steps must produce strictly monotonic step_num (no duplicate 13, 13, 13)
    for i in 0..14_i64 {
        record_craft_session_step(&mut sessions, &ring_a, &fake_diff, &[], &icons, 1010 + i);
    }
    let steps_a = lookup_craft_session_steps(&mut sessions, &ring_a, 1030);
    assert_eq!(steps_a.len(), 12);
    for w in steps_a.windows(2) {
        assert_eq!(w[1].step_num, w[0].step_num + 1, "step_num must stay strictly monotonic");
    }
    assert_eq!(steps_a.last().unwrap().step_num, 15);

    // 3. Plain Ctrl+C Magic 35% MS Boots (no Ctrl+Alt+C affix_kind) still qualify as elite Magic craft base
    let plain_ctrlc_boots = parse_item("\
Item Class: Boots
Rarity: Magic
Sprinter's Greaves
--------
Item Level: 80
--------
35% increased Movement Speed").unwrap();
    let pcb_rep = score_rare_item(&plain_ctrlc_boots);
    assert_eq!(pcb_rep.suggested_action, "craft");
    assert!(pcb_rep.score >= 50);

    // 4. ru_market_items_map folds ё -> е reliably
    assert!(crate::parser::ru_to_en_dynamic_market_name("Артефакт чёрной косы").is_some());
    assert!(crate::parser::ru_to_en_dynamic_market_name("Артефакт черной косы").is_some());

    // 5. 2H Staff with +3 Phys Spells + Mana + weak T7 Spell Dmg (1 ex on Trade) must not hit Rank A (76)
    let staff_plus3 = parse_item("\
Класс предмета: Посохи
Редкость: Редкий
Нежелающий набалдашник
Посох друида
--------
Уровень предмета: 80
--------
{ Префикс \"Магический\" (Уровень: 3) }
+3 к уровню всех камней умений физических чар
{ Префикс \"Сизый\" (Уровень: 1) — Мана }
+326(300-330) к максимуму маны
{ Префикс \"Тёмный\" (Уровень: 7) — Чародейский }
На 11(10-15)% больше урона от чар
{ Суффикс \"моторики\" (Уровень: 4) — Скорость }
29(26-31)% повышение скорости сотворения чар
{ Суффикс \"виртуоза\" (Уровень: 4) — Характеристика }
+21(20-24) к интеллекту
{ Суффикс \"лёгкости\" (Уровень: 2) }
30(25-32)% снижение требований к характеристикам").unwrap();
    let sp3_rep = score_rare_item(&staff_plus3);
    assert!(
        sp3_rep.score <= 64,
        "2H Staff with +3 Spells + Mana + T7 Spell Dmg (1 ex on Trade) should be <= 64, got {}",
        sp3_rep.score
    );
}

#[test]
fn v021_live_playtest_calibrations_and_regressions() {
    use crate::ai::{deterministic_fallback, VerdictAction};
    use crate::storage::CachedPrice;
    use std::collections::VecDeque;

    // 1. Inverted roll range `19(20--10)%` parses as 3% (NOT 97%) and Unique Tablet -> CHECK TRADE
    let tablet_raw = "\
Класс предмета: Плитки
Редкость: Уникальный
Рэкласт под осадой
Плитка Разлома
--------
Уровень предмета: 81
--------
{ Собственное свойство }
Добавляет Потусторонний Разлом на карту
Осталось зарядов - 5
--------
{ Уникальное свойство }
Ульи Разлома на карте выпускают дополнительных волн ульерожденных: 2(2-5)
{ Уникальное свойство }
19(20--10)% уменьшение размера групп монстров в Разломах на карте
{ Уникальное свойство }
Нестабильные Разломы на карте порождают 2(2-5) дополнительных редких монстров при стабилизации";
    let tablet = parse_item(tablet_raw).expect("valid unique tablet");
    let inv_mod = tablet
        .mods
        .iter()
        .find(|m| m.text.contains("уменьшение размера групп"))
        .expect("inverted pack size mod");
    assert_eq!(
        inv_mod.roll_pct,
        Some(3),
        "19(20--10)% reduced pack size is 1pt off worst (20), must be 3% not 97%"
    );
    assert!(!inv_mod.is_overroll);
    let cheap_price = CachedPrice {
        item_name: "Wraeclast Besieged".into(),
        category: "unique:map".into(),
        exalted_value: 1.0,
        chaos_value: Some(0.05),
        divine_value: 0.0028,
        source: "poe2scout (13704 lots)".into(),
        updated_at: 0,
    };
    let tab_verdict = deterministic_fallback(&tablet, Some(&cheap_price), 2.0, "ru");
    assert_eq!(tab_verdict.action, VerdictAction::Keep);
    assert_eq!(tab_verdict.action_label.as_deref(), Some("ПРОВЕРИТЬ"));

    // 2. Exceptional base (+28% quality) must return ОБРАЗЦОВАЯ, NEVER НА РАЗБОР
    let exc_boots = parse_item("\
Класс предмета: Сапоги
Редкость: Обычный
Образцовые Сандалии с обмотками
--------
Качество: +28% (augmented)
Энергетический щит: 87 (augmented)
--------
Требуется: Уровень 65, 86 Инт
--------
Уровень предмета: 80").unwrap();
    let exc_v = deterministic_fallback(&exc_boots, None, 2.0, "ru");
    assert_eq!(exc_v.action, VerdictAction::Keep);
    assert_eq!(exc_v.action_label.as_deref(), Some("ОБРАЗЦОВАЯ"));

    // 3. Salvageable Magic/Rare trash (2 sockets / +19% quality) -> НА РАЗБОР instead of Trash
    let sock_robe = parse_item("\
Класс предмета: Нательные доспехи
Редкость: Волшебный
Маркизское Оперённое одеяние панацеи
--------
Энергетический щит: 153
--------
Гнезда: S S
--------
Уровень предмета: 81
--------
{ Префикс \"Маркизское\" (Уровень: 5) }
+44(43-46) к духу
{ Суффикс \"панацеи\" (Уровень: 2) — Хаос, Состояние }
51(55-51)% уменьшение длительности отравления на вас").unwrap();
    let sock_v = deterministic_fallback(&sock_robe, None, 2.0, "ru");
    assert_eq!(sock_v.action, VerdictAction::Keep);
    assert_eq!(sock_v.action_label.as_deref(), Some("НА РАЗБОР"));

    // 4. Finished 0P/0S 0-Life single-res Ring with weak +67 Mana (Trade ~1 ex) <= 62 (NOT 90 Rank S)
    let ring_1ex = parse_item("\
Класс предмета: Кольца
Редкость: Редкий
Беспамятное око
Кольцо с топазом
--------
Уровень предмета: 82
--------
{ Префикс \"Лазурный\" (Уровень: 7) — Мана }
+67(60-74) к максимуму маны
{ Префикс \"Электрический\" (Уровень: 5) — Урон, Стихийный, Молния }
16(15-19)% увеличение урона от молнии
{ Префикс \"Кладоискателя\" (Уровень: 2) — Выпадение }
15(13-16)% повышение редкости найденных предметов
{ Суффикс \"мастерства\" (Уровень: 3) — Чародейский, Скорость }
15(14-16)% повышение скорости сотворения чар
{ Суффикс \"фантома\" (Уровень: 1) — Характеристика }
+31(31-33) к ловкости
{ Суффикс \"шторма\" (Уровень: 4) — Стихийный, Молния, Сопротивление }
+28(26-30)% к сопротивлению молнии").unwrap();
    let r1_rep = score_rare_item(&ring_1ex);
    assert!(r1_rep.score <= 62, "0-Life single-res Ring should be <= 62, got {}", r1_rep.score);

    // 4b. Real 5-14 div Ring (T1 Life + T1 All Res + T2 Chaos Res + T1 Chaos Dmg) stays Rank S (>= 90)
    let ring_div = parse_item("\
Класс предмета: Кольца
Редкость: Редкий
Скорбящий вихрь
Кольцо без камня
--------
Уровень предмета: 82
--------
{ Префикс \"Несокрушимый\" (Уровень: 1) — Здоровье }
+138(120-139) к максимуму здоровья
{ Префикс \"Разлагающий\" (Уровень: 1) — Урон, Хаос }
40(35-40)% увеличение урона хаосом
{ Префикс \"Сапфировый\" (Уровень: 7) — Мана }
+77(60-79) к максимуму маны
{ Суффикс \"радуги\" (Уровень: 1) — Стихийный, Сопротивление }
+15(14-16)% к сопротивлению всем стихиям
{ Суффикс \"хаоса\" (Уровень: 2) — Хаос, Сопротивление }
+23(20-23)% к сопротивлению хаосу
{ Суффикс \"силы\" (Уровень: 8) — Характеристика }
+8(5-8) к силе").unwrap();
    let rdiv_rep = score_rare_item(&ring_div);
    assert!(rdiv_rep.score >= 90, "Real multi-div Ring must stay >= 90, got {}", rdiv_rep.score);

    // 4c. Solar Amulet (0P/0S) with +10 Spirit implicit, 0 HP, 0 Res -> <= 58 (NOT 80)
    let solar_ammy = parse_item("\
Класс предмета: Амулеты
Редкость: Редкий
Скорбящая защита
Солнечный амулет
--------
Уровень предмета: 81
--------
{ Собственное свойство }
+10(10-15) к духу
--------
{ Префикс \"Переливающийся\" (Уровень: 8) — Энергетический щит }
+24(21-24) к максимуму энергетического щита
{ Префикс \"Маревый\" (Уровень: 4) — Уклонение }
32(27-32)% увеличение уклонения
{ Префикс \"Сизый\" (Уровень: 4) — Мана }
+143(125-149) к максимуму маны
{ Суффикс \"вселенной\" (Уровень: 3) — Характеристика }
+19(19-20) ко всем характеристикам
{ Суффикс \"таланта\" (Уровень: 3) — Чародейский, Скорость }
17(17-18)% повышение скорости сотворения чар
{ Суффикс \"мудреца\" (Уровень: 3) — Характеристика }
+27(25-27) к интеллекту").unwrap();
    let sa_rep = score_rare_item(&solar_ammy);
    assert!(sa_rep.score <= 58, "0-Skill/0-Life/0-Res Solar Amulet must be <= 58, got {}", sa_rep.score);

    // 4d. Low-ES 0P/0S Focus without +Skills (Trade ~1 ex) -> <= 46 (NOT 73 Rank A)
    let weak_focus = parse_item("\
Класс предмета: Фокусы
Редкость: Редкий
Несчастное пристанище
Фокус лучей
--------
Энергетический щит: 150 (augmented)
--------
Уровень предмета: 82
--------
{ Префикс \"Сизый\" (Уровень: 2) — Мана }
+143(125-149) к максимуму маны
{ Префикс \"Искрящийся\" (Уровень: 5) — Энергетический щит }
+44(38-45) к максимуму энергетического щита
{ Префикс \"Озарённый\" (Уровень: 5) — Мана, Энергетический щит }
30(27-32)% увеличение энергетического щита
+21(20-24) к максимуму маны
{ Суффикс \"разрушения\" (Уровень: 2) — Критический }
30(28-32)% увеличение бонуса к критическому урону от чар
{ Суффикс \"шторма\" (Уровень: 4) — Стихийный, Молния, Сопротивление }
+26(26-30)% к сопротивлению молнии
{ Суффикс \"восстановления\" (Уровень: 4) — Энергетический щит }
18(15-19)% повышение скорости перезарядки энергетического щита").unwrap();
    let wf_rep = score_rare_item(&weak_focus);
    assert!(wf_rep.score <= 46, "Low-ES 0-Skill Focus must be <= 46, got {}", wf_rep.score);

    // 5. Magic & early 3-mod Rare craft continuity (Divine Crown + Corsair Coat)
    let magic_crown = parse_item("\
Класс предмета: Шлемы
Редкость: Волшебный
Блаженная Корона божества магмы
--------
Броня: 289 (augmented)
Энергетический щит: 84 (augmented)
--------
Уровень предмета: 81
--------
{ Префикс \"Блаженная\" (Уровень: 1) — Броня, Энергетический щит }
+92(86-102) к броне
+29(26-29) к максимуму энергетического щита
{ Суффикс \"магмы\" (Уровень: 2) — Стихийный, Огонь, Сопротивление }
+36(36-40)% к сопротивлению огню").unwrap();
    assert_eq!(score_rare_item(&magic_crown).suggested_action, "craft");

    let rare_3mod_crown = parse_item("\
Класс предмета: Шлемы
Редкость: Редкий
Агонический стражник
Корона божества
--------
Броня: 494 (augmented)
Энергетический щит: 144 (augmented)
--------
Уровень предмета: 81
--------
{ Префикс \"Блаженная\" (Уровень: 1) — Броня, Энергетический щит }
+92(86-102) к броне
+29(26-29) к максимуму энергетического щита
{ Ремесленное Префикс \"Сущностный\" (Уровень: 1) }
71(68-79)% повышение брони и энергетического щита
{ Суффикс \"магмы\" (Уровень: 2) — Стихийный, Огонь, Сопротивление }
+36(36-40)% к сопротивлению огню").unwrap();
    assert_eq!(score_rare_item(&rare_3mod_crown).suggested_action, "craft");

    let magic_coat = parse_item("\
Класс предмета: Нательные доспехи
Редкость: Волшебный
Бараний Плащ корсара Бэмита
--------
Уклонение: 573 (augmented)
--------
Уровень предмета: 82
--------
{ Собственное свойство — Скорость }
5% повышение скорости передвижения
--------
{ Префикс \"Бараний\" (Уровень: 3) — Здоровье, Уклонение }
27(27-32)% увеличение уклонения
+28(26-32) к максимуму здоровья
{ Суффикс \"Бэмита\" (Уровень: 1) — Хаос, Сопротивление }
+25(24-27)% к сопротивлению хаосу").unwrap();
    let mc_rep = score_rare_item(&magic_coat);
    assert_eq!(mc_rep.suggested_action, "craft");
    assert!(mc_rep.score >= 50);

    // 6. False Magic -> Rare craft match MUST return None when a Magic mod disappeared
    let magic_em = parse_item("\
Класс предмета: Самоцветы
Редкость: Волшебный
Стрелковый Изумруд пропитки
--------
Уровень предмета: 81
--------
9% увеличение урона снарядов
7% увеличение длительности наносящих урон состояний на врагах").unwrap();
    let rare_em = parse_item("\
Класс предмета: Самоцветы
Редкость: Редкий
Ветреный раритет
Изумруд
--------
Уровень предмета: 81
--------
14% увеличение урона умениями фрагментов
8% увеличение силы прокола
7% увеличение длительности наносящих урон состояний на врагах
10% увеличение длительности эффекта оберега").unwrap();
    let mut craft_hist: VecDeque<CraftSnapshot> = VecDeque::new();
    let m_rep = score_rare_item(&magic_em);
    assert!(compute_craft_diff(&mut craft_hist, &magic_em, Some(m_rep.score), Some(&m_rep.grade), &m_rep.breakdown, 1000).is_none());
    let r_rep = score_rare_item(&rare_em);
    assert!(
        compute_craft_diff(&mut craft_hist, &rare_em, Some(r_rep.score), Some(&r_rep.grade), &r_rep.breakdown, 1060).is_none(),
        "Unrelated Rare jewel missing a Magic mod must NOT falsely match as Regal craft"
    );

    // 7. Attack Weapon +93 pDPS Exalt slam must NOT drop score or report miss
    let qs_before = parse_item("\
Класс предмета: Боевые посохи
Редкость: Редкий
Чудесная песнь
Боевой посох спящего
--------
Физический урон: 205-288 (augmented)
Атак в секунду: 1.60 (augmented)
--------
Уровень предмета: 80
--------
{ Префикс \"Егерский\" (Уровень: 2) — Атака }
+440(347-450) к меткости
{ Префикс \"Кровожадный\" (Уровень: 4) — Урон, Физический, Атака }
116(110-134)% увеличение физического урона
{ Суффикс \"умения\" (Уровень: 2) }
30% снижение требований к характеристикам
{ Суффикс \"битвы\" (Уровень: 2) — Атака }
+4 к уровню всех камней умений ближнего боя
{ Суффикс \"знаменитости\" (Уровень: 5) — Атака, Скорость }
14(14-16)% повышение скорости атаки").unwrap();
    let qs_after = parse_item("\
Класс предмета: Боевые посохи
Редкость: Редкий
Чудесная песнь
Боевой посох спящего
--------
Физический урон: 253-356 (augmented)
Атак в секунду: 1.60 (augmented)
--------
Уровень предмета: 80
--------
{ Префикс \"Егерский\" (Уровень: 2) — Атака }
+440(347-450) к меткости
{ Префикс \"Кровожадный\" (Уровень: 4) — Урон, Физический, Атака }
116(110-134)% увеличение физического урона
{ Префикс \"Калечащий\" (Уровень: 5) — Урон, Физический, Атака }
Добавляет от 20(13-20) до 34(23-34) физического урона
{ Суффикс \"умения\" (Уровень: 2) }
30% снижение требований к характеристикам
{ Суффикс \"битвы\" (Уровень: 2) — Атака }
+4 к уровню всех камней умений ближнего боя
{ Суффикс \"знаменитости\" (Уровень: 5) — Атака, Скорость }
14(14-16)% повышение скорости атаки").unwrap();
    let qb = score_rare_item(&qs_before);
    let qa = score_rare_item(&qs_after);
    assert!(
        qa.score >= qb.score,
        "Slamming +93 pDPS must not drop score ({} -> {})",
        qb.score,
        qa.score
    );
    let mut qs_hist: VecDeque<CraftSnapshot> = VecDeque::new();
    let _ = compute_craft_diff(&mut qs_hist, &qs_before, Some(qb.score), Some(&qb.grade), &qb.breakdown, 2000);
    let qs_diff = compute_craft_diff(&mut qs_hist, &qs_after, Some(qa.score), Some(&qa.grade), &qa.breakdown, 2010)
        .expect("should produce exalt craft diff");
    assert_eq!(qs_diff.outcome, "win");
    assert!(qs_diff.summary_ru.contains("DPS"), "expected DPS gain in summary: {}", qs_diff.summary_ru);
}
