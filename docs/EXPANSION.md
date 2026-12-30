# Winter Roads / Expansion slice

This build keeps the existing Nordpass renderer and adds six gameplay layers
without changing the protected cabin display.

- Adaptive headlights react to darkness, fog, precipitation, speed and braking
  traffic. `L` creates a temporary manual override and the option lives in
  `Settings / Gameplay`.
- Cockpit mirrors keep the existing three-pane HDR rear camera and GLB UV
  projection. The mirror projection has a regression test that checks all
  three panes and their UV bounds.
- The route is divided into four named chapters for the HUD and career loop.
  The current procedural Nordpass geometry remains the source of truth for
  physics, the minimap and scenery seams.
- Traffic already has lane-aware passing and braking. A new alert layer calls
  out slow traffic and nearby overtakes without duplicating the map warning.
- Cabin visibility now responds to cold moisture, fog, speed and wiper motion.
  The compact HUD card shows the current clarity while the cockpit display
  remains untouched.
- Sprint completion awards credits and reputation. Clean runs unlock the next
  route chapter and reputation unlocks up to three profile upgrades. Older
  `settings.json` files load with a zeroed career record.

## Startup focus fix

The game no longer asks winit to create a hidden borderless fullscreen window.
Fullscreen is applied with a native `SetWindowPos` call using `SWP_NOACTIVATE`
and the game window is shown without `focus_window()`. This removes the code
path that could synthesize Alt during background tests and avoids stealing the
foreground from the current application.

The observed Alt+Tab event from the previous test window was a foreground
change between Discord and ChatGPT. Winter Roads was not running at that exact
timestamp, although its old hidden fullscreen creation path was a genuine
activation risk and is now removed.
