# WINTER ROADS • материалы и лицензии

## Автомобиль

[Tesla M3 model](https://sketchfab.com/3d-models/tesla-m3-model-3a602469d7874d1397efa67182198705) — [wintrez](https://sketchfab.com/wintrez), [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/).

File supplied in the original workspace. Attribution, URL and license are reproduced from the GLB asset.extras metadata. The GLB is unchanged. At runtime the game scales, rotates and recenters it, assigns wheel and steering joints, generates a lower-detail mesh, changes material response and paint, draws instruments and applies damage. No author or manufacturer endorsement is implied.

Контрольная сумма SHA-256 исходного GLB и игровой копии совпадает.

`D60C89E6DF9D1B8C4F376A6315CE817A437BE963E120F239C1B06912BBBD273C`

Значения физики и варианты привода приблизительные. Игра не связана с Tesla, Inc. Права на торговые марки и другие обозначения принадлежат их владельцам. Другие модели из исходного каталога не входят в сборку.

## Окружение и аудио

Атлас дальних елей spruce.png и прозрачная текстура хвойной ветви bough.png созданы для этой сцены с помощью OpenAI ImageGen. Объёмная геометрия ели, знаков, кустарника, камней и ландшафта формируется кодом. Четыре бесшовные карты aggregate.png, powder.png, bark.png и leather.png рассчитаны локально генератором engine-scene/examples/bake_surfaces.rs. Цвет, освещение, небо и осадки рассчитываются шейдерами. Звуки генерируются алгоритмически, воспроизводятся через Kira. Музыка и сторонние аудиозаписи отсутствуют. Segoe UI читается из каталога шрифтов Windows и в архив не включён.

## Экран запуска

Created by Klieer. В заставке использованы логотипы [wgpu](https://github.com/gfx-rs/wgpu/blob/trunk/logo.png) и [Bevy](https://github.com/bevyengine/bevy/blob/main/assets/branding/bevy_logo_dark.png). Игра использует wgpu для графики и bevy_ecs для работы с игровыми объектами.

## Технологии и их роль

| Проект | Роль в Winter Roads |
| --- | --- |
| [Bevy ECS](https://github.com/bevyengine/bevy) | `World`, `Schedule`, сущности игрока и трафика, ресурсы физики и порядок систем в `engine-core`. Используется только модуль ECS, полный Bevy не подключается. |
| [wgpu](https://github.com/gfx-rs/wgpu) | DX12-устройство, поверхности, буферы, render passes и WGSL-пайплайны в `engine-renderer`. Шейдеры находятся в `assets/shaders/`. |
| [winit](https://github.com/rust-windowing/winit) | Окно, события клавиатуры и мыши. |
| [Kira](https://github.com/tesselode/kira) | Сведение процедурных звуков шин, подвески, ветра и трафика. |

Остальные зависимости перечислены в `Cargo.toml`, а точные версии закреплены в
`Cargo.lock`. Пакет Windows включает `THIRD_PARTY.txt` с уведомлениями и адресами
исходных дистрибутивов, включая неизменённый
[triple_buffer 9.0.1](https://crates.io/crates/triple_buffer/9.0.1) под MPL-2.0.
