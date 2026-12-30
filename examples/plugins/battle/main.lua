-- Begins a custom battle as the screen for it in Native does: with the same scripts and variables.

-- `mt_quick_battle_battle` in ID_mission_templates.py.
local QUICK_BATTLE = 35

-- The scripts take the value of a slider, which goes up faster and faster behind 25.
local function slider(men)
	if men <= 25 then return men end
	if men <= 75 then return math.floor(25 + (men - 25) / 2) end
	return math.floor(50 + (men - 75) / 5)
end

plugin.on_step(function(step)
	-- The first step runs `game_start`.
	if step.number ~= 2 then return end
	local settings, script, vars = plugin.settings, game.script, game.gvar
	game.call_script(script.game_quick_start)
	vars.g_quick_battle_army_1_size = slider(settings.own)
	vars.g_quick_battle_army_2_size = slider(settings.enemies)
	local scene = vars.g_quick_battle_map
	local archers = settings.archers
	local cavalry = math.min(settings.cavalry, 100 - archers)
	local infantry = 100 - archers - cavalry
	game.modify_visitors_at_site(scene)
	game.reset_visitors()
	-- The first entry point of each side, its faction, and whether the player is on it.
	for _, side in ipairs({ { 0, vars.g_quick_battle_team_1_faction, 1 }, { 16, vars.g_quick_battle_team_2_faction, 0 } }) do
		game.call_script(script.spawn_quick_battle_army, side[1], side[2], infantry, archers, cavalry, 0, side[3])
	end
	game.set_jump_mission(QUICK_BATTLE)
	game.jump_to_scene(scene, 0)
	game.change_screen_mission()
end)
