//! Словари терминов для игр: распознаватель и переводчик без них путают жаргон.
pub struct Game {
    pub id: &'static str,
    pub name: &'static str,
    /// Как игру называют в заголовках. Пишется строчными.
    aliases: &'static [&'static str],
    pub terms: &'static [(&'static str, &'static str)],
    /// Имена для отслеживания в патчах: вид, название, другие написания. Первым идёт русское.
    pub names: &'static [Name],
}

/// hero | class | weapon | item | mode
pub type Name = (&'static str, &'static str, &'static [&'static str]);

pub const GAMES: [Game; 13] = [
    Game { id: "cs2", name: "Counter-Strike 2", aliases: &["cs2", "cs 2", "counter-strike", "counter strike", "csgo", "cs:go", "кс2", "кс 2", "контр-страйк"],
        terms: &[("smoke", "дым"), ("flash", "флешка"), ("molotov", "молотов"), ("eco round", "эко-раунд"), ("force buy", "форс-бай"), ("full buy", "полная закупка"),
            ("entry fragger", "энтри-фраггер"), ("lurker", "люркер"), ("spray", "спрей"), ("peek", "пик"), ("clutch", "клатч"), ("defuse", "дефьюз"), ("bomb site", "плент"),
            ("retake", "ретейк"), ("headshot", "хедшот"), ("trade kill", "размен"), ("economy", "экономика"), ("one tap", "ваншот"), ("bunny hop", "распрыжка"), ("rotate", "ротация")],
        names: &[
            ("weapon", "AK-47", &["АК-47", "калаш"]), ("weapon", "M4A4", &["М4А4"]), ("weapon", "M4A1-S", &["М4А1-С", "m4 silencer"]),
            ("weapon", "AWP", &["АВП", "авик"]), ("weapon", "Desert Eagle", &["Дигл", "deagle"]), ("weapon", "Glock-18", &["Глок", "glock"]),
            ("weapon", "USP-S", &["ЮСП", "usp"]), ("weapon", "P250", &["П250"]), ("weapon", "Five-SeveN", &["Файв-севен"]),
            ("weapon", "Tec-9", &["Тек-9"]), ("weapon", "CZ75-Auto", &["cz75"]), ("weapon", "Dual Berettas", &["Беретты"]),
            ("weapon", "R8 Revolver", &["Револьвер"]), ("weapon", "Galil AR", &["Галил", "galil"]), ("weapon", "FAMAS", &["Фамас"]),
            ("weapon", "SG 553", &["sg553", "krieg"]), ("weapon", "AUG", &["АУГ"]), ("weapon", "SSG 08", &["scout", "муха"]),
            ("weapon", "SCAR-20", &["Скар-20"]), ("weapon", "G3SG1", &[]), ("weapon", "MAC-10", &["Мак-10"]), ("weapon", "MP9", &["МП9"]),
            ("weapon", "MP7", &["МП7"]), ("weapon", "MP5-SD", &["МП5"]), ("weapon", "UMP-45", &["УМП-45"]), ("weapon", "P90", &["П90"]),
            ("weapon", "PP-Bizon", &["Бизон", "bizon"]), ("weapon", "Nova", &[]), ("weapon", "XM1014", &[]), ("weapon", "MAG-7", &["Маг-7"]),
            ("weapon", "Sawed-Off", &["Обрез"]), ("weapon", "M249", &[]), ("weapon", "Negev", &["Негев"]),
            ("weapon", "Zeus x27", &["Зевс", "zeus", "taser"]), ("item", "Kevlar", &["Броня", "armor"]), ("item", "Defuse Kit", &["Набор сапёра"]),
            ("item", "Decoy", &["Ложная граната"]), ("item", "HE Grenade", &["Осколочная граната", "high explosive"]),
            ("mode", "Premier", &["Премьер"]), ("mode", "Competitive", &["Соревновательный"]), ("mode", "Wingman", &["Напарники"]),
            ("mode", "Deathmatch", &["Бой насмерть"]), ("mode", "Arms Race", &["Гонка вооружений"]), ("mode", "Mirage", &["Мираж"]),
            ("mode", "Inferno", &["Инферно"]), ("mode", "Dust II", &["Даст 2", "dust 2"]), ("mode", "Nuke", &["Нюк"]),
            ("mode", "Ancient", &["Эншент"]), ("mode", "Anubis", &["Анубис"]), ("mode", "Overpass", &["Оверпасс"]), ("mode", "Vertigo", &["Вертиго"]),
            ("mode", "Train", &["Трейн"]),
        ] },
    Game { id: "dota2", name: "Dota 2", aliases: &["dota 2", "dota2", "dota", "дота", "the international"],
        terms: &[("creep", "крип"), ("lane", "линия"), ("mid lane", "мид"), ("offlane", "сложная линия"), ("safe lane", "лёгкая линия"), ("jungle", "лес"), ("ward", "вард"),
            ("smoke", "смок"), ("roshan", "Рошан"), ("buyback", "байбек"), ("last hit", "ластхит"), ("deny", "денай"), ("gank", "ганк"), ("carry", "керри"), ("support", "саппорт"),
            ("ultimate", "ульта"), ("cooldown", "перезарядка"), ("ancient", "Древний"), ("teamfight", "тимфайт"), ("aegis", "Аегис"), ("draft", "драфт")],
        names: &[
            ("hero", "Anti-Mage", &["Антимаг"]), ("hero", "Axe", &["Акс"]), ("hero", "Bane", &["Бейн"]), ("hero", "Bloodseeker", &["Бладсикер"]),
            ("hero", "Crystal Maiden", &["Кристал Мейден"]), ("hero", "Drow Ranger", &["Дроу Рейнджер"]), ("hero", "Earthshaker", &["Эртшейкер"]),
            ("hero", "Juggernaut", &["Джаггернаут"]), ("hero", "Mirana", &["Мирана"]), ("hero", "Morphling", &["Морфлинг"]),
            ("hero", "Shadow Fiend", &["Шадоу Финд"]), ("hero", "Phantom Lancer", &["Фантом Лансер"]), ("hero", "Puck", &["Пак"]),
            ("hero", "Pudge", &["Пудж"]), ("hero", "Razor", &["Рейзор"]), ("hero", "Sand King", &["Санд Кинг"]),
            ("hero", "Storm Spirit", &["Шторм Спирит"]), ("hero", "Sven", &["Свен"]), ("hero", "Tiny", &["Тайни"]),
            ("hero", "Vengeful Spirit", &["Венга"]), ("hero", "Windranger", &["Виндрейнджер"]), ("hero", "Zeus", &["Зевс"]),
            ("hero", "Kunkka", &["Кункка"]), ("hero", "Lina", &["Лина"]), ("hero", "Lion", &["Лион"]), ("hero", "Shadow Shaman", &["Шадоу Шаман"]),
            ("hero", "Slardar", &["Слардар"]), ("hero", "Tidehunter", &["Тайдхантер"]), ("hero", "Witch Doctor", &["Вич Доктор"]),
            ("hero", "Lich", &["Лич"]), ("hero", "Riki", &["Рики"]), ("hero", "Enigma", &["Энигма"]), ("hero", "Tinker", &["Тинкер"]),
            ("hero", "Sniper", &["Снайпер"]), ("hero", "Necrophos", &["Некрофос"]), ("hero", "Warlock", &["Варлок"]),
            ("hero", "Queen of Pain", &["Квопа"]), ("hero", "Venomancer", &["Веномансер"]), ("hero", "Faceless Void", &["Войд"]),
            ("hero", "Wraith King", &["Рейз Кинг"]), ("hero", "Death Prophet", &["Дес Профет"]), ("hero", "Phantom Assassin", &["Фантом Ассасин"]),
            ("hero", "Templar Assassin", &["Темплар Ассасин"]), ("hero", "Viper", &["Вайпер"]), ("hero", "Luna", &["Луна"]),
            ("hero", "Dragon Knight", &["Драгон Найт"]), ("hero", "Dazzle", &["Даззл"]), ("hero", "Clockwerk", &["Клокверк"]),
            ("hero", "Leshrac", &["Лешрак"]), ("hero", "Nature's Prophet", &["Фурион"]), ("hero", "Lifestealer", &["Лайфстилер"]),
            ("hero", "Dark Seer", &["Дарк Сир"]), ("hero", "Clinkz", &["Клинкз"]), ("hero", "Omniknight", &["Омникнайт"]),
            ("hero", "Enchantress", &["Энчантресс"]), ("hero", "Huskar", &["Хускар"]), ("hero", "Night Stalker", &["Найт Сталкер"]),
            ("hero", "Broodmother", &["Бруда"]), ("hero", "Bounty Hunter", &["Баунти Хантер"]), ("hero", "Weaver", &["Вивер"]),
            ("hero", "Jakiro", &["Джакиро"]), ("hero", "Batrider", &["Бэтрайдер"]), ("hero", "Chen", &["Чен"]), ("hero", "Spectre", &["Спектра"]),
            ("hero", "Ancient Apparition", &["Аппарат"]), ("hero", "Doom", &["Дум"]), ("hero", "Ursa", &["Урса"]),
            ("hero", "Spirit Breaker", &["Спирит Брейкер", "баратрум"]), ("hero", "Gyrocopter", &["Гирокоптер"]), ("hero", "Alchemist", &["Алхимик"]),
            ("hero", "Invoker", &["Инвокер"]), ("hero", "Silencer", &["Сайленсер"]), ("hero", "Outworld Destroyer", &["ОД"]),
            ("hero", "Lycan", &["Ликан"]), ("hero", "Brewmaster", &["Брюмастер"]), ("hero", "Shadow Demon", &["Шадоу Демон"]),
            ("hero", "Lone Druid", &["Лон Друид"]), ("hero", "Chaos Knight", &["Хаос Найт"]), ("hero", "Meepo", &["Мипо"]),
            ("hero", "Treant Protector", &["Трент"]), ("hero", "Ogre Magi", &["Огр Маг"]), ("hero", "Undying", &["Андаинг"]),
            ("hero", "Rubick", &["Рубик"]), ("hero", "Disruptor", &["Дизраптор"]), ("hero", "Nyx Assassin", &["Никс"]),
            ("hero", "Naga Siren", &["Нага"]), ("hero", "Keeper of the Light", &["Котл"]), ("hero", "Io", &["Ио"]), ("hero", "Visage", &["Визаж"]),
            ("hero", "Slark", &["Сларк"]), ("hero", "Medusa", &["Медуза"]), ("hero", "Troll Warlord", &["Тролль"]),
            ("hero", "Centaur Warrunner", &["Кентавр"]), ("hero", "Magnus", &["Магнус"]), ("hero", "Timbersaw", &["Тимберсо"]),
            ("hero", "Bristleback", &["Бристлбек"]), ("hero", "Tusk", &["Туск"]), ("hero", "Skywrath Mage", &["Скаймаг"]),
            ("hero", "Abaddon", &["Абаддон"]), ("hero", "Elder Titan", &["Элдер Титан"]), ("hero", "Legion Commander", &["Легионка"]),
            ("hero", "Techies", &["Течис"]), ("hero", "Ember Spirit", &["Эмбер Спирит"]), ("hero", "Earth Spirit", &["Эрт Спирит"]),
            ("hero", "Underlord", &["Андерлорд"]), ("hero", "Terrorblade", &["Террорблейд"]), ("hero", "Phoenix", &["Феникс"]),
            ("hero", "Oracle", &["Оракул"]), ("hero", "Winter Wyvern", &["Виверна"]), ("hero", "Arc Warden", &["Арк Варден"]),
            ("hero", "Monkey King", &["Манки Кинг"]), ("hero", "Dark Willow", &["Дарк Виллоу"]), ("hero", "Pangolier", &["Панголиер"]),
            ("hero", "Grimstroke", &["Гримстрок"]), ("hero", "Hoodwink", &["Худвинк"]), ("hero", "Void Spirit", &["Войд Спирит"]),
            ("hero", "Snapfire", &["Снапфаер"]), ("hero", "Mars", &["Марс"]), ("hero", "Ringmaster", &["Рингмастер"]),
            ("hero", "Dawnbreaker", &["Дейбрейкер"]), ("hero", "Marci", &["Марси"]), ("hero", "Primal Beast", &["Праймал Бист"]),
            ("hero", "Muerta", &["Муэрта"]), ("hero", "Kez", &["Кез"]), ("item", "Black King Bar", &["БКБ", "bkb"]),
            ("item", "Blink Dagger", &["Блинк", "blink"]), ("item", "Aghanim's Scepter", &["Аганим", "aghanims scepter"]),
            ("item", "Aghanim's Shard", &["Шард", "aghanims shard"]), ("item", "Battle Fury", &["Бэттл Фьюри", "bfury"]),
            ("item", "Manta Style", &["Манта", "manta"]), ("item", "Butterfly", &["Бабочка"]), ("item", "Daedalus", &["Дедал"]),
            ("item", "Divine Rapier", &["Рапира", "rapier"]), ("item", "Radiance", &["Радик"]), ("item", "Force Staff", &["Форс Стафф"]),
            ("item", "Glimmer Cape", &["Глиммер"]), ("item", "Boots of Travel", &["Тревела"]), ("item", "Power Treads", &["Тред"]),
            ("item", "Linken's Sphere", &["Линка", "linkens sphere"]), ("item", "Assault Cuirass", &["Кираса"]), ("mode", "Turbo", &["Турбо"]),
            ("mode", "Ability Draft", &["Драфт способностей"]), ("mode", "Captains Mode", &["Режим капитанов"]), ("mode", "All Pick", &["Олл пик"]),
        ] },
    Game { id: "lol", name: "League of Legends", aliases: &["league of legends", "лига легенд", "lolesports"],
        terms: &[("minion", "миньон"), ("jungler", "лесник"), ("bot lane", "нижняя линия"), ("top lane", "верхняя линия"), ("mid lane", "центральная линия"), ("gank", "ганк"),
            ("ward", "тотем"), ("baron", "Барон"), ("dragon", "дракон"), ("nexus", "Нексус"), ("ultimate", "ульта"), ("cooldown", "перезарядка"), ("farm", "фарм"), ("skillshot", "скиллшот"), ("ability power", "сила умений")],
        names: &[] },
    Game { id: "valorant", name: "Valorant", aliases: &["valorant", "валорант"],
        terms: &[("spike", "спайк"), ("agent", "агент"), ("duelist", "дуэлянт"), ("controller", "специалист"), ("sentinel", "страж"), ("initiator", "зачинщик"), ("smoke", "дым"),
            ("flash", "флешка"), ("ultimate", "ульта"), ("peek", "пик"), ("defuse", "обезвреживание"), ("plant", "установка"), ("eco round", "эко-раунд"), ("clutch", "клатч"), ("retake", "ретейк")],
        names: &[
            ("hero", "Astra", &["Астра"]), ("hero", "Breach", &["Брич"]), ("hero", "Brimstone", &["Бримстоун"]), ("hero", "Chamber", &["Чембер"]),
            ("hero", "Clove", &["Клов"]), ("hero", "Cypher", &["Сайфер"]), ("hero", "Deadlock", &["Дедлок"]), ("hero", "Fade", &["Фейд"]),
            ("hero", "Gekko", &["Гекко"]), ("hero", "Harbor", &["Харбор"]), ("hero", "Iso", &["Айсо"]), ("hero", "Jett", &["Джетт"]),
            ("hero", "KAY/O", &["Кейо"]), ("hero", "Killjoy", &["Киллджой"]), ("hero", "Neon", &["Неон"]), ("hero", "Omen", &["Омен"]),
            ("hero", "Phoenix", &["Феникс"]), ("hero", "Raze", &["Рейз"]), ("hero", "Reyna", &["Рейна"]), ("hero", "Sage", &["Сейдж"]),
            ("hero", "Skye", &["Скай"]), ("hero", "Sova", &["Сова"]), ("hero", "Viper", &["Вайпер"]), ("hero", "Vyse", &["Вайс"]),
            ("hero", "Yoru", &["Ёру"]), ("hero", "Tejo", &["Техо"]), ("hero", "Waylay", &["Вэйлэй"]), ("weapon", "Vandal", &["Вандал"]),
            ("weapon", "Phantom", &["Фантом"]), ("weapon", "Operator", &["Оператор"]), ("weapon", "Sheriff", &["Шериф"]),
            ("weapon", "Ghost", &["Гост"]), ("weapon", "Classic", &["Классик"]), ("weapon", "Frenzy", &["Френзи"]), ("weapon", "Spectre", &["Спектр"]),
            ("weapon", "Stinger", &["Стингер"]), ("weapon", "Bulldog", &["Бульдог"]), ("weapon", "Guardian", &["Гардиан"]),
            ("weapon", "Marshal", &["Маршал"]), ("weapon", "Outlaw", &["Аутло"]), ("weapon", "Judge", &["Джадж"]), ("weapon", "Bucky", &["Баки"]),
            ("weapon", "Odin", &[]), ("weapon", "Ares", &["Арес"]), ("mode", "Spike Rush", &["Быстрая установка"]),
            ("mode", "Swiftplay", &["Быстрая игра"]), ("mode", "Team Deathmatch", &["Командный бой"]), ("mode", "Escalation", &["Эскалация"]),
        ] },
    Game { id: "apex", name: "Apex Legends", aliases: &["apex legends", "apex", "апекс"],
        terms: &[("ring", "кольцо"), ("squad", "отряд"), ("legend", "легенда"), ("knocked", "сбит с ног"), ("armor swap", "смена брони"), ("care package", "груз снабжения"),
            ("third party", "третий отряд"), ("respawn beacon", "маяк возрождения"), ("ultimate", "ульта"), ("shield cell", "щитовая ячейка"), ("loot", "лут"), ("drop", "высадка")],
        names: &[
            ("hero", "Bloodhound", &["Бладхаунд"]), ("hero", "Gibraltar", &["Гибралтар"]), ("hero", "Lifeline", &["Лайфлайн"]),
            ("hero", "Pathfinder", &["Патфайндер"]), ("hero", "Wraith", &["Рейф"]), ("hero", "Bangalore", &["Бангалор"]),
            ("hero", "Caustic", &["Каустик"]), ("hero", "Mirage", &["Мираж"]), ("hero", "Octane", &["Октейн"]), ("hero", "Wattson", &["Уотсон"]),
            ("hero", "Crypto", &["Крипто"]), ("hero", "Revenant", &["Ревенант"]), ("hero", "Loba", &["Лоба"]), ("hero", "Rampart", &["Рампарт"]),
            ("hero", "Horizon", &["Хорайзон"]), ("hero", "Fuse", &["Фьюз"]), ("hero", "Valkyrie", &["Валькирия"]), ("hero", "Seer", &["Сиэр"]),
            ("hero", "Ash", &["Эш"]), ("hero", "Mad Maggie", &["Бешеная Мэгги"]), ("hero", "Newcastle", &["Ньюкасл"]),
            ("hero", "Vantage", &["Вантаж"]), ("hero", "Catalyst", &["Каталист"]), ("hero", "Ballistic", &["Баллистик"]),
            ("hero", "Conduit", &["Кондуит"]), ("hero", "Alter", &["Альтер"]), ("hero", "Sparrow", &["Спэрроу"]), ("weapon", "R-301", &["р301"]),
            ("weapon", "R-99", &["р99"]), ("weapon", "VK-47 Flatline", &["Флэтлайн", "flatline"]), ("weapon", "Hemlok", &["Хемлок"]),
            ("weapon", "Havoc", &["Хэвок"]), ("weapon", "Wingman", &["Вингмен"]), ("weapon", "Peacekeeper", &["Миротворец"]),
            ("weapon", "Mastiff", &["Мастифф"]), ("weapon", "Kraber", &["Крабер"]), ("weapon", "Sentinel", &["Сентинел"]),
            ("weapon", "Longbow", &["Лонгбоу"]), ("weapon", "Volt", &["Вольт"]), ("weapon", "Prowler", &["Праулер"]),
            ("weapon", "C.A.R.", &["CAR SMG"]), ("weapon", "Nemesis", &["Немезида"]), ("weapon", "Devotion", &["Девоушен"]),
            ("weapon", "L-STAR", &["Л-Стар"]), ("weapon", "Rampage", &["Рампейдж"]), ("weapon", "Spitfire", &["Спитфайр"]),
            ("weapon", "Mozambique", &["Мозамбик"]), ("weapon", "EVA-8", &["ева 8"]), ("weapon", "Bocek", &["Бочек"]),
        ] },
    Game { id: "poe2", name: "Path of Exile 2", aliases: &["path of exile", "poe2", "poe 2", "poe"],
        terms: &[("build", "билд"), ("ascendancy", "восхождение"), ("currency", "валюта"), ("orb", "сфера"), ("passive tree", "дерево пассивных умений"), ("skill gem", "камень умения"),
            ("support gem", "камень поддержки"), ("energy shield", "энергетический щит"), ("evasion", "уклонение"), ("waystone", "путевой камень"), ("endgame", "эндгейм"), ("crit", "крит"),
            ("league", "лига"), ("mapping", "прохождение карт"), ("dodge roll", "перекат"), ("loot", "лут")],
        names: &[
            ("class", "Warrior", &["Воин"]), ("class", "Ranger", &["Рейнджер"]), ("class", "Huntress", &["Охотница"]), ("class", "Witch", &["Ведьма"]),
            ("class", "Sorceress", &["Волшебница"]), ("class", "Mercenary", &["Наёмник"]), ("class", "Monk", &["Монах"]),
            ("class", "Druid", &["Друид"]),
        ] },
    Game { id: "souls", name: "Elden Ring и Dark Souls", aliases: &["elden ring", "dark souls", "nightreign", "bloodborne", "sekiro", "элден ринг"],
        terms: &[("rune", "руна"), ("site of grace", "место благодати"), ("bonfire", "костёр"), ("parry", "парирование"), ("poise", "баланс"), ("stagger", "ошеломление"),
            ("dodge roll", "перекат"), ("ashes of war", "пепел войны"), ("spirit ash", "прах духа"), ("flask", "фляга"), ("boss", "босс"), ("build", "билд"), ("bleed", "кровотечение"), ("fog gate", "туманная стена")],
        names: &[] },
    Game { id: "minecraft", name: "Minecraft", aliases: &["minecraft", "майнкрафт", "hypixel"],
        terms: &[("creeper", "крипер"), ("redstone", "редстоун"), ("nether", "Незер"), ("the end", "Энд"), ("enchantment", "зачарование"), ("mob", "моб"), ("spawner", "спавнер"),
            ("pickaxe", "кирка"), ("netherite", "незерит"), ("villager", "житель"), ("crafting table", "верстак"), ("chunk", "чанк"), ("ender dragon", "дракон Края"), ("mod", "мод")],
        names: &[] },
    Game { id: "wow", name: "World of Warcraft", aliases: &["world of warcraft", "wow classic", "варкрафт"],
        terms: &[("raid", "рейд"), ("dungeon", "подземелье"), ("tank", "танк"), ("healer", "лекарь"), ("dps", "урон в секунду"), ("aggro", "агро"), ("pull", "пулл"), ("wipe", "вайп"),
            ("mythic plus", "эпохальный ключ"), ("cooldown", "перезарядка"), ("talent", "талант"), ("buff", "бафф"), ("guild", "гильдия"), ("auction house", "аукцион"), ("loot", "добыча")],
        names: &[
            ("class", "Warrior", &["Воин"]), ("class", "Paladin", &["Паладин"]), ("class", "Hunter", &["Охотник"]), ("class", "Rogue", &["Разбойник"]),
            ("class", "Priest", &["Жрец"]), ("class", "Shaman", &["Шаман"]), ("class", "Mage", &["Маг"]), ("class", "Warlock", &["Чернокнижник"]),
            ("class", "Monk", &["Монах"]), ("class", "Druid", &["Друид"]), ("class", "Demon Hunter", &["Охотник на демонов"]),
            ("class", "Death Knight", &["Рыцарь смерти"]), ("class", "Evoker", &["Пробудитель"]),
        ] },
    Game { id: "overwatch", name: "Overwatch", aliases: &["overwatch", "овервотч"],
        terms: &[("payload", "груз"), ("tank", "танк"), ("support", "поддержка"), ("damage hero", "герой урона"), ("ultimate", "ульта"), ("push", "натиск"), ("flank", "фланг"),
            ("overtime", "овертайм"), ("counter pick", "контрпик"), ("cooldown", "перезарядка"), ("dive", "дайв")],
        names: &[
            ("hero", "Ana", &["Ана"]), ("hero", "Ashe", &["Эш"]), ("hero", "Baptiste", &["Батист"]), ("hero", "Bastion", &["Бастион"]),
            ("hero", "Brigitte", &["Бригитта"]), ("hero", "Cassidy", &["Кэссиди"]), ("hero", "D.Va", &["Дива", "dva"]),
            ("hero", "Doomfist", &["Кулак Смерти"]), ("hero", "Echo", &["Эхо"]), ("hero", "Genji", &["Гэндзи"]), ("hero", "Hanzo", &["Хандзо"]),
            ("hero", "Illari", &["Иллари"]), ("hero", "Junker Queen", &["Королева Стервятников"]), ("hero", "Junkrat", &["Крысавчик"]),
            ("hero", "Juno", &["Юнона"]), ("hero", "Kiriko", &["Кирико"]), ("hero", "Lifeweaver", &["Ткач Жизни"]),
            ("hero", "Lúcio", &["Лусио", "lucio"]), ("hero", "Mauga", &["Мауга"]), ("hero", "Mei", &["Мэй"]), ("hero", "Mercy", &["Ангел"]),
            ("hero", "Moira", &["Мойра"]), ("hero", "Orisa", &["Ориса"]), ("hero", "Pharah", &["Фарра"]), ("hero", "Ramattra", &["Раматтра"]),
            ("hero", "Reaper", &["Жнец"]), ("hero", "Reinhardt", &["Райнхардт"]), ("hero", "Roadhog", &["Турбосвин"]), ("hero", "Sigma", &["Сигма"]),
            ("hero", "Sojourn", &["Соджорн"]), ("hero", "Soldier: 76", &["Солдат-76"]), ("hero", "Sombra", &["Сомбра"]),
            ("hero", "Symmetra", &["Симметра"]), ("hero", "Torbjörn", &["Торбьорн", "torbjorn"]), ("hero", "Tracer", &["Трейсер"]),
            ("hero", "Venture", &["Авентюра"]), ("hero", "Widowmaker", &["Роковая Вдова"]), ("hero", "Winston", &["Уинстон"]),
            ("hero", "Wrecking Ball", &["Таран"]), ("hero", "Zarya", &["Заря"]), ("hero", "Zenyatta", &["Дзенъятта"]),
        ] },
    Game { id: "fortnite", name: "Fortnite", aliases: &["fortnite", "фортнайт"],
        terms: &[("storm", "шторм"), ("battle bus", "боевой автобус"), ("battle pass", "боевой пропуск"), ("build", "постройка"), ("edit", "редактирование"), ("victory royale", "королевская победа"),
            ("chest", "сундук"), ("shield", "щит"), ("loot", "лут"), ("skin", "скин"), ("box fight", "бокс-файт")],
        names: &[] },
    Game { id: "pubg", name: "PUBG", aliases: &["pubg", "battlegrounds", "пубг", "пабг"],
        terms: &[("circle", "зона"), ("blue zone", "синяя зона"), ("red zone", "красная зона"), ("airdrop", "аирдроп"), ("squad", "отряд"), ("scope", "прицел"), ("recoil", "отдача"),
            ("loot", "лут"), ("suppressor", "глушитель"), ("chicken dinner", "победа"), ("prone", "лёжа")],
        names: &[
            ("weapon", "M416", &["М416"]), ("weapon", "AKM", &["АКМ"]), ("weapon", "Beryl M762", &["Берил", "beryl"]), ("weapon", "SCAR-L", &["Скар"]),
            ("weapon", "G36C", &[]), ("weapon", "QBZ", &[]), ("weapon", "AUG", &["АУГ"]), ("weapon", "Groza", &["Гроза"]),
            ("weapon", "Kar98k", &["Кар98", "kar98"]), ("weapon", "M24", &["М24"]), ("weapon", "AWM", &["АВМ"]), ("weapon", "Mini14", &["Мини14"]),
            ("weapon", "SKS", &["СКС"]), ("weapon", "SLR", &[]), ("weapon", "Mk14", &["Мк14"]), ("weapon", "Mk12", &[]),
            ("weapon", "UMP45", &["УМП45"]), ("weapon", "Vector", &["Вектор"]), ("weapon", "Micro UZI", &["Узи", "uzi"]),
            ("weapon", "DP-28", &["ДП-28"]), ("weapon", "M249", &[]), ("weapon", "Crossbow", &["Арбалет"]), ("mode", "Erangel", &["Эрангель"]),
            ("mode", "Miramar", &["Мирамар"]), ("mode", "Sanhok", &["Санок"]), ("mode", "Vikendi", &["Викенди"]), ("mode", "Taego", &["Тэго"]),
            ("mode", "Deston", &["Дестон"]), ("mode", "Rondo", &["Рондо"]), ("mode", "Ranked", &["Рейтинговый"]),
        ] },
    Game { id: "tarkov", name: "Escape from Tarkov", aliases: &["escape from tarkov", "tarkov", "тарков"],
        terms: &[("extract", "выход"), ("extraction", "эвакуация"), ("scav", "дикий"), ("raid", "рейд"), ("stash", "схрон"), ("flea market", "барахолка"), ("wipe", "вайп"), ("trader", "торговец"),
            ("armor class", "класс брони"), ("rig", "разгрузка"), ("keycard", "ключ-карта"), ("hideout", "убежище"), ("ammo", "патроны"), ("loot", "лут")],
        names: &[] },
];

impl Game {
    /// Упомянута ли игра в тексте. Текст строчными.
    pub fn called(&self, text: &str) -> bool {
        self.aliases.iter().any(|a| has_word(text, a))
    }
}

pub fn get(id: &str) -> Option<&'static Game> {
    GAMES.iter().find(|g| g.id == id)
}

/// Есть ли слово или фраза в тексте целиком: «ult» не должно находиться внутри «result».
pub fn has_word(text: &str, phrase: &str) -> bool {
    let edge = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
    let mut from = 0;
    while let Some(i) = text[from..].find(phrase) {
        let (a, b) = (from + i, from + i + phrase.len());
        let rest = &text[b..];
        // Множественное число английских слов тоже подходит.
        let plural = rest.strip_prefix('s').is_some_and(|r| edge(r.chars().next()));
        if edge(text[..a].chars().next_back()) && (edge(rest.chars().next()) || plural) {
            return true;
        }
        from = a + text[a..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

/// Адрес портрета. Открытые картинки по имени есть только у Dota 2, у остальных игр страница рисует знак сама.
pub fn picture(game: &str, kind: &str, name: &str) -> Option<String> {
    let folder = match (game, kind) {
        ("dota2", "hero") => "heroes",
        ("dota2", "item") => "items",
        _ => return None,
    };
    // Имена внутри игры остались со времён первой Dota.
    const OLD: [(&str, &str); 28] = [
        ("Anti-Mage", "antimage"), ("Shadow Fiend", "nevermore"), ("Windranger", "windrunner"), ("Zeus", "zuus"), ("Necrophos", "necrolyte"),
        ("Queen of Pain", "queenofpain"), ("Wraith King", "skeleton_king"), ("Clockwerk", "rattletrap"), ("Nature's Prophet", "furion"),
        ("Lifestealer", "life_stealer"), ("Doom", "doom_bringer"), ("Outworld Destroyer", "obsidian_destroyer"), ("Treant Protector", "treant"),
        ("Io", "wisp"), ("Centaur Warrunner", "centaur"), ("Magnus", "magnataur"), ("Timbersaw", "shredder"), ("Underlord", "abyssal_underlord"),
        ("Vengeful Spirit", "vengefulspirit"), ("Aghanim's Scepter", "ultimate_scepter"), ("Battle Fury", "bfury"), ("Manta Style", "manta"),
        ("Daedalus", "greater_crit"), ("Divine Rapier", "rapier"), ("Boots of Travel", "travel_boots"), ("Linken's Sphere", "sphere"),
        ("Assault Cuirass", "assault"), ("Blink Dagger", "blink"),
    ];
    let file = OLD.iter().find(|o| o.0 == name).map_or_else(|| name.to_lowercase().replace('\'', "").replace([' ', '-'], "_"), |o| o.1.to_string());
    Some(format!("https://cdn.cloudflare.steamstatic.com/apps/dota2/images/dota_react/{folder}/{file}.png"))
}

/// Определяет игру по заголовку, категории и меткам видео. Чем раньше и чаще упомянута, тем вероятнее.
pub fn detect(topic: &str) -> Option<&'static Game> {
    let t = topic.to_lowercase();
    GAMES
        .iter()
        .filter_map(|g| {
            let hits: Vec<usize> = g.aliases.iter().filter(|a| has_word(&t, a)).filter_map(|a| t.find(*a)).collect();
            let first = *hits.iter().min()?;
            Some((hits.len() * 400 + 2000usize.saturating_sub(first), g))
        })
        .max_by_key(|x| x.0)
        .map(|x| x.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_have_plain_addresses() {
        for (k, n, _) in GAMES[1].names {
            if let Some(p) = picture("dota2", k, n) {
                let file = p.rsplit('/').next().unwrap();
                assert!(file.trim_end_matches(".png").chars().all(|c| c.is_ascii_lowercase() || c == '_'), "{p}");
            }
        }
        assert!(picture("cs2", "weapon", "AWP").is_none());
    }

    #[test]
    fn finds_the_game() {
        for (t, want) in [
            ("s1mple's INSANE clutch - CS2 Highlights", Some("cs2")),
            ("Dota 2 7.38 patch rundown", Some("dota2")),
            ("Новый билд в Path of Exile 2", Some("poe2")),
            ("Лучшие моменты | Дота 2", Some("dota2")),
            ("Cooking pasta at home", None),
            ("The climax of the story", None),
            ("I poked the bear", None),
            ("Minecraft but it is Elden Ring", Some("minecraft")),
        ] {
            assert_eq!(detect(t).map(|g| g.id), want, "{t}");
        }
    }

    #[test]
    fn whole_words_only() {
        assert!(!has_word("final result", "ult"));
        assert!(has_word("two smokes mid", "smoke"));
        assert!(!has_word("smoked", "smoke"));
        assert!(has_word("он кинул дым.", "дым"));
        assert!(!has_word("", "x"));
    }

    #[test]
    fn dictionaries_are_clean() {
        for g in &GAMES {
            for (a, b) in g.terms {
                assert_eq!(*a, a.to_lowercase(), "{}", g.id);
                assert!(!b.is_empty());
            }
            let mut k: Vec<_> = g.terms.iter().map(|t| t.0).collect();
            k.sort_unstable();
            let n = k.len();
            k.dedup();
            assert_eq!(n, k.len(), "повтор в {}", g.id);
            let mut k: Vec<_> = g.names.iter().map(|t| t.1).collect();
            k.sort_unstable();
            let n = k.len();
            k.dedup();
            assert_eq!(n, k.len(), "повтор имён в {}", g.id);
            assert!(g.names.iter().all(|x| matches!(x.0, "hero" | "class" | "weapon" | "item" | "mode")));
        }
    }
}
