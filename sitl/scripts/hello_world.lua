-- Example ArduPilot Lua script (SITL: sitl/scripts is bind-mounted to ./scripts).
-- Every *.lua in that folder starts at boot when SCR_ENABLE=1.
--
-- Pattern: do work, then `return update, delay_ms` so the VM calls you again.
-- A script that does not return a function runs once and exits (old hello_world).
--
-- Edit this file, then recreate SITL so the engine reloads it:
--   ./scripts/sitl_up.sh local
--   cargo run -p gcs_cli -- monitor

local ticks = 0

local function update()
  ticks = ticks + 1
  local mode = vehicle:get_mode()
  local armed = arming:is_armed()
  gcs:send_text(6, string.format("gcs_rust tick=%d mode=%d armed=%s", ticks, mode, tostring(armed)))
  return update, 2000
end

gcs:send_text(6, "gcs_rust: hello_world.lua loaded")
return update, 2000
