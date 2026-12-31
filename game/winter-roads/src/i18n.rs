//! Only player-facing screen text. Vehicle and key identifiers stay unchanged in saves.
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Ru,
    En,
}
impl Language {
    pub fn toggle(&mut self) {
        *self = match *self {
            Self::Ru => Self::En,
            Self::En => Self::Ru,
        };
    }
    pub fn pick<'a>(self, en: &'a str, ru: &'a str) -> &'a str {
        if self == Self::Ru { ru } else { en }
    }
    pub fn tr(self, en: &str) -> &str {
        if self == Self::En {
            return en;
        }
        match en {
            "Garage" => "Гараж",
            "Drive" => "Заезд",
            "Customize" => "Тюнинг",
            "Done" => "Готово",
            "Rims" => "Диски",
            "Window tint" => "Тонировка",
            "Suspension" => "Подвеска",
            "Tires" => "Шины",
            "Upholstery" => "Отделка салона",
            "Factory" => "С завода",
            "Bronze alloy" => "Бронза",
            "Polished silver" => "Полированное серебро",
            "Light tint" => "Лёгкая",
            "Medium tint" => "Средняя",
            "Dark tint" => "Тёмная",
            "Standard" => "Стандартная",
            "Sport  -25 mm" => "Спорт  -25 мм",
            "Winter  +30 mm" => "Зимняя  +30 мм",
            "Winter friction" => "Зимние фрикционные",
            "Studded winter" => "Зимние шипованные",
            "Ivory leather" => "Светлая кожа",
            "Cognac leather" => "Коньячная кожа",
            "Alcantara" => "Алькантара",
            "HUD" => "Экран",
            "Driving HUD (F1)" => "Интерфейс в пути (F1)",
            "Speed and power" => "Скорость и мощность",
            "Map and road hazards" => "Карта и опасности",
            "Lights and signals" => "Свет и сигналы",
            "Lane assist indicator" => "Индикатор полосы",
            "Driving notices" => "Уведомления в пути",
            "Impact report" => "Повреждения",
            "Sprint timing" => "Таймер спринта",
            "Settings" => "Настройки",
            "About" => "Об игре",
            "Main menu" => "Главное меню",
            "Paused" => "Пауза",
            "Resume" => "Продолжить",
            "Free drive" => "Свободная езда",
            "Sprint" => "Спринт",
            "Nordpass Sprint" => "Спринт Nordpass",
            "Retry" => "Заново",
            "Paint" => "Цвет кузова",
            "Drivetrain" => "Привод",
            "Dual motor" => "Полный",
            "Rear drive" => "Задний",
            "Crimson red" => "Малиновый",
            "Pearl white" => "Белый перламутр",
            "Midnight blue" => "Тёмно-синий",
            "Graphite" => "Графит",
            "Obsidian" => "Обсидиан",
            "Steel blue" => "Синяя сталь",
            "Glacier silver" => "Ледяное серебро",
            "Pine green" => "Хвойный",
            "Solar orange" => "Оранжевый",
            "Alpine plum" => "Сливовый",
            "Exit" => "Выход",
            "Select" => "Выбрать",
            "Back" => "Назад",
            "Cancel" => "Отмена",
            "Reset" => "Сброс",
            "Zoom" => "Зум",
            "Cycle" => "Вкладка",
            "Adjust" => "Задать",
            "Change" => "Изменить",
            "Rebind" => "Сменить",
            "Wheel" => "Колесо",
            "RMB" => "ПКМ",
            "Mouse" => "Мышь",
            "Drag" => "Мышь",
            "Graphics" => "Графика",
            "Audio" => "Звук",
            "Controls" => "Клавиши",
            "Gameplay" => "Игра",
            "Weather" => "Погода",
            "Resolution" => "Разрешение",
            "Window mode" => "Режим окна",
            "Windowed" => "В окне",
            "Borderless" => "Без рамки",
            "Fullscreen" => "Полный экран",
            "VSync" => "Верт. синхронизация",
            "Shadows" => "Тени",
            "Forest detail" => "Детализация леса",
            "Reflections" => "Отражения",
            "Anti-aliasing" => "Сглаживание",
            "Effects" => "Эффекты",
            "Bloom" => "Свечение",
            "FPS limit" => "Лимит FPS",
            "Quality preset" => "Качество графики",
            "On" => "Вкл.",
            "Off" => "Выкл.",
            "Low" => "Низкое",
            "Medium" => "Среднее",
            "High" => "Высокое",
            "Forest" => "Лес",
            "Sky" => "Небо",
            "Performance" => "Скорость",
            "Balanced" => "Баланс",
            "Custom" => "Вручную",
            "Unlimited" => "Без лимита",
            "Master" => "Общая громкость",
            "Vehicle" => "Машина",
            "Environment" => "Окружение",
            "Interface" => "Интерфейс",
            "Accelerate" => "Газ",
            "Brake / reverse" => "Тормоз / задний ход",
            "Steer left" => "Поворот влево",
            "Steer right" => "Поворот вправо",
            "Handbrake" => "Ручной тормоз",
            "Beam mode" => "Режим фар",
            "Left indicator" => "Левый поворотник",
            "Right indicator" => "Правый поворотник",
            "Hazard lights" => "Аварийка",
            "Cabin light" => "Свет в салоне",
            "Defroster" => "Обогрев стёкол",
            "Headlights" => "Фары",
            "Camera" => "Камера",
            "Recover" => "Вернуть машину",
            "Look left" => "Взгляд влево",
            "Look right" => "Взгляд вправо",
            "Windshield wipers" | "Wipers" => "Дворники",
            "Pedals (hold in cockpit)" => "Педали (удерж.)",
            "Press a key" => "Нажмите клавишу",
            "Stability control" => "Стабилизация",
            "Traction control" => "Антипробуксовка",
            "Units" => "Единицы",
            "Lane centering" => "Удержание полосы",
            "Route display" => "Маршрут",
            "Keyboard steering" => "Руль с клавиатуры",
            "Mouse sensitivity" => "Скорость мыши",
            "Camera auto-return" => "Возврат камеры",
            "Invert mouse Y" => "Инверсия мыши Y",
            "Steering sensitivity" => "Чувствит. руля",
            "Controller" => "Контроллер",
            "Adaptive headlights" => "Адаптивные фары",
            "Passing" => "Обгон",
            "Overtaking" => "Обгон рядом",
            "Gamepad" => "Геймпад",
            "Wheel Y" => "Руль Y",
            "Wheel Y/Z" => "Руль Y/Z",
            "Wheel Y/R" => "Руль Y/R",
            "Keyboard" => "Клавиатура",
            "Race" => "Гонки",
            "Guided" => "С помощью",
            "Direct" => "Прямой",
            "Arcade" => "Аркада",
            "km/h" => "км/ч",
            "mph" => "миль/ч",
            "Precipitation" => "Осадки",
            "Time of day" => "Время суток",
            "Dynamic weather" => "Смена погоды",
            "Clear" => "Ясно",
            "Overcast" => "Пасмурно",
            "Light snow" => "Слабый снег",
            "Heavy snow" => "Снегопад",
            "Blizzard" => "Метель",
            "Fog" => "Туман",
            "Night storm" => "Ночная буря",
            "Rain" => "Дождь",
            "AUTO" => "Авто",
            "OFF" => "Выкл.",
            "Lane assist" => "В полосе",
            "On ice" => "Гололёд",
            "Gold" => "Золото",
            "Silver" => "Серебро",
            "Bronze" => "Бронза",
            "Finish" => "Финиш",
            "Best" => "Рекорд",
            "Split 1" => "Сектор 1",
            "Split 2" => "Сектор 2",
            "New personal best" => "Личный рекорд",
            "Photo" => "Фото",
            "Grid" => "Сетка",
            "Pan" => "Сдвиг",
            "Orbit" => "Обзор",
            "Lens" => "Угол",
            "Time" => "Время",
            "Aim" => "Цель",
            "Lights" => "Фары",
            "Hide" => "Скрыть",
            "Save" => "Снять",
            "Saved to captures" => "Снимок сохранён",
            _ => en,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{PAINT, ROWS, Settings, TABS};
    #[test]
    fn russian_default_and_saved_language() {
        let mut s: Settings = serde_json::from_str(r#"{"paint":3}"#).unwrap();
        assert_eq!(s.language, Language::Ru);
        s.language.toggle();
        let copy: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(copy.language, Language::En);
        assert_eq!(copy.paint, 3);
        assert_eq!(copy.language.tr("Garage"), "Garage");
    }
    #[test]
    fn labels_have_russian_translations() {
        for &label in ROWS
            .iter()
            .flat_map(|r| r.iter())
            .chain(TABS.iter())
            .chain(PAINT.iter().map(|p| &p.0))
            .chain(engine_core::PRESETS.iter())
        {
            if label != "ABS" {
                assert_ne!(Language::Ru.tr(label), label, "{label}");
            }
        }
    }
}
