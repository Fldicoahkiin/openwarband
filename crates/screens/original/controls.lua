-- What controls look like. Places count from that of the control, and grow with its size.
--
-- `mesh` is the usual one, `over` that under the pointer, `held` that while it is pressed, and `on` that of what is
-- switched on. `touch` says what a press there does.
return {
	-- One without a frame. Its letters are placed by the script.
	button = { { "text", text = "{text}", over = 0x057805 } },
	-- What a player can say.
	answer = {
		{ "picture", mesh = "dlg_button", held = "dlg_button_down", touch = "whole" },
		{ "text", text = "{text}", at = { 467.6, 4 }, scale = 1.3, over = 0x057805 },
	},
	game_button = {
		{ "picture", mesh = "medium_button", held = "medium_button_down", at = { -74, -1 }, scale = 0.56,
			touch = "whole" },
		-- Smaller if it is wider than `most`.
		{ "text", text = "{text}", at = { 0, 4.1 }, scale = 1.3, most = 101, over = 0x057805, off = 0x8C7E60 },
	},
	-- These begin at their place, and are 38 units high at a scale of 1.
	short = {
		{ "picture", mesh = "short_button", held = "short_button_down", scale = 0.5, touch = "whole" },
		{ "text", text = "{text}", at = { 58, 5 }, scale = 1.3, most = 94, over = 0x057805, off = 0x8C7E60 },
	},
	medium = {
		{ "picture", mesh = "medium_button", held = "medium_button_down", scale = 0.5, touch = "whole" },
		{ "text", text = "{text}", at = { 69, 5 }, scale = 1.3, most = 112, over = 0x057805, off = 0x8C7E60 },
	},
	long = {
		{ "picture", mesh = "longer_button", held = "longer_button_down", scale = 0.5, touch = "whole" },
		{ "text", text = "{text}", at = { 180, 6 }, scale = 1.3, most = 330, over = 0x057805, off = 0x8C7E60 },
	},
	page_tab = {
		{ "picture", mesh = "short_button", held = "short_button_down", on = "short_button_down", scale = 0.5, touch = "whole" },
		{ "text", text = "{text}", at = { 58, 5 }, scale = 1.3, most = 104, over = 0x057805, off = 0x8C7E60 },
	},
	in_game_button = {
		{ "picture", mesh = "mp_inventory_button", at = { -106.15, 0 }, touch = "whole" },
		{ "text", text = "{text}", at = { 0, 4.2 }, scale = 1.3, over = 0x057805 },
	},
	-- Those of the options and of saved games.
	tab = {
		{ "picture", mesh = "button2_up", over = "button2_hl", held = "button2_down", on = "button2_down",
			at = { -42, 0 }, scale = { 0.629, 0.505 }, touch = "whole" },
		{ "text", text = "{text}", at = { 0, 9 }, scale = 0.95, most = 78 },
	},
	-- Those on the bar of the map.
	map_button = {
		{ "picture", mesh = "short_button", held = "short_button_down", at = { -57.1, -13.5 }, scale = { 0.508, 0.422 },
			touch = "whole" },
		{ "text", text = "{text}", at = { 0, -10.5 }, scale = 1, most = 88, over = 0x057805, off = 0x6B5F48 },
	},
	saved_game = {
		{ "picture", mesh = "restore_game_panel", over = "restore_game_panel_down", on = "restore_game_panel_down",
			touch = "whole" },
	},
	wide_number = {
		{ "picture", mesh = "text_box_border_l", scale = { 0.25, 0.23 }, touch = "typing" },
		{ "picture", mesh = "text_box_border_m", at = { 6.25, 0 }, scale = { 0.333, 0.23 }, touch = "typing" },
		{ "picture", mesh = "text_box_border_r", at = { 72.85, 0 }, scale = { 0.25, 0.23 }, touch = "typing" },
		{ "text", text = "{value}", at = { -2, 1.6 }, align = "left", colour = 0xFFFFFF, off = 0x606060 },
		{ "picture", mesh = "small_arrow_up", over = "small_arrow_up_hl", held = "small_arrow_up_clicked",
			at = { 81, 12.6 }, scale = 0.14, touch = "more" },
		{ "picture", mesh = "small_arrow_down", over = "small_arrow_down_hl", held = "small_arrow_down_clicked",
			at = { 81, -1 }, scale = 0.14, touch = "less" },
	},
	check = { { "picture", mesh = "checkbox_off", on = "checkbox_on", touch = "whole" } },
	-- Their meshes come from whoever makes them.
	image_button = { { "picture", mesh = "{first}", held = "{second}", on = "{second}", touch = "whole" } },
	check_box = { { "picture", mesh = "{first}", on = "{second}", touch = "whole" } },

	-- The handle goes as far to either side as `slides` says.
	slider = {
		{ "picture", mesh = "slider_hor", at = { -122.2, 0.5 }, scale = 0.985, touch = "track" },
		{ "picture", mesh = "handle_hor", at = { -1.1, 1.2 }, slides = 116, touch = "track" },
	},
	progress = {
		{ "picture", mesh = "slidebar_new_dark", at = { -128, 26 }, scale = { 0.1176, 0.2016 }, lies = true },
		{ "picture", mesh = "slidebar_new_mid", at = { -125.06, 26 }, scale = { 0.25012, 0.2016 }, lies = true },
		{ "picture", mesh = "slidebar_new_light", at = { 125.06, 26 }, scale = { 0.1176, 0.2016 }, lies = true },
		-- From nothing to `fills` times its size.
		{ "picture", mesh = "progressbar_handle", at = { -124, 5.6 }, scale = { 0.342, 0.67 }, fills = true },
		{ "picture", mesh = "handle_hor", at = { -1.1, 1.2 }, slides = 116 },
	},

	number_box = {
		{ "picture", mesh = "text_box_border_l", scale = { 0.25, 0.26 }, touch = "typing" },
		{ "picture", mesh = "text_box_border_m", at = { 6.25, 0 }, scale = { 0.1875, 0.26 }, touch = "typing" },
		{ "picture", mesh = "text_box_border_r", at = { 43.75, 0 }, scale = { 0.25, 0.26 }, touch = "typing" },
		{ "text", text = "{value}", at = { -2, 2.6 }, align = "left", colour = 0xFFFFFF, off = 0x606060 },
		{ "picture", mesh = "small_arrow_up", over = "small_arrow_up_hl", held = "small_arrow_up_clicked",
			at = { 52, 13.8 }, scale = 0.133, touch = "more" },
		{ "picture", mesh = "small_arrow_down", over = "small_arrow_down_hl", held = "small_arrow_down_clicked",
			at = { 52, 0 }, scale = 0.133, touch = "less" },
	},
	-- As high as it is wide: 50 at a scale of 1.
	plus = {
		{ "picture", mesh = "button1_up", over = "button1_hl", held = "button1_down", scale = 0.681, touch = "whole" },
		{ "text", text = "+", at = { 25, -3 }, scale = 2.6, colour = 0x000000 },
	},
	-- 263 units wide and 26.2 high.
	member = {
		{ "picture", mesh = "party_member_button", on = "party_member_button_pressed", at = { 29.5, 4.1 },
			scale = { 0.4373, 0.3803 }, touch = "whole" },
		{ "text", text = "{text}", at = { 131.5, 3.5 }, most = 206 },
	},
	slot = { { "picture", mesh = "inventory_slot", touch = "whole" } },
	-- The window of things has pictures of its own behind what is worn.
	worn = { { "picture", mesh = "inventory_slot", touch = "whole", alpha = 0 } },
	simple_text_box = {
		{ "picture", mesh = "text_box_border_l", scale = { 0.25, 0.26 }, touch = "typing" },
		{ "picture", mesh = "text_box_border_m", at = { 6.25, 0 }, scale = { 0.9375, 0.26 }, touch = "typing" },
		{ "picture", mesh = "text_box_border_r", at = { 193.75, 0 }, scale = { 0.25, 0.26 }, touch = "typing" },
		{ "text", text = "{text}", at = { -2, 2.6 }, align = "left", colour = 0xFFFFFF },
	},
	text_box = {
		{ "picture", mesh = "party_button", at = { -143.5, 0 }, scale = 0.5, touch = "typing" },
		{ "text", text = "{text}", at = { 0, 2.6 }, colour = 0x000000 },
	},

	combo = {
		{ "picture", mesh = "button_drop", over = "button_drop_hl", held = "button_drop_clicked",
			at = { -108.5, 0 }, scale = { 1, 0.5 }, touch = "whole" },
		{ "text", text = "{chosen}", at = { 0, 6.6 }, colour = 0x000000, off = 0x8C7E60 },
		-- One for each thing to choose from, while the list is open.
		{ "box", open = true, at = { -108.5, -29.15 }, step = -29.15,
			{ "picture", mesh = "button_drop_child", over = "button_drop_child_hl", scale = { 1, 0.5 },
				touch = "item" },
			{ "text", text = "{item}", at = { 107.5, 3.7 }, scale = 0.9, colour = 0x000000 } },
	},
	list_box = {
		{ "box", step = 29.15,
			-- `hidden` is seen only under the pointer.
			{ "picture", mesh = "button_drop_child", over = "button_drop_child_hl", scale = { 1, 0.5 },
				touch = "item", hidden = true },
			{ "text", text = "{item}", at = { 107.5, 3.7 }, scale = 0.9, colour = 0x000000 } },
	},
	combo_label = {
		{ "picture", mesh = "cb_ui_title_panel", at = { -120, 0 }, scale = 0.4 },
		{ "picture", mesh = "cb_ui_comp_arrow_l_d", over = "cb_ui_comp_arrow_l_hl", held = "cb_ui_comp_arrow_l_p",
			at = { -164, 0 }, scale = 0.4, touch = "less" },
		{ "picture", mesh = "cb_ui_comp_arrow_r_d", over = "cb_ui_comp_arrow_r_hl", held = "cb_ui_comp_arrow_r_p",
			at = { 120, 0 }, scale = 0.4, touch = "more" },
		{ "text", text = "{chosen}", at = { 0, 7.5 }, colour = 0x000000, off = 0x8C8A75 },
	},

	-- Behind names of people and what is told about things. The corners are the upper left and then clockwise.
	plate = {
		{ "plate", mesh = { "frame_corner_a", "frame_corner_b", "frame_corner_c", "frame_corner_d" }, scale = 0.6,
			beyond = { 10, 10 }, alpha = 0.6 },
	},

	-- Beside what scrolls: the trough and the handle, each with a lower end, a middle and an upper end.
	scroll_bar = {
		{ "bar", at = { 10, 0 }, wide = 10.5, ends = 1.26,
			mesh = { "slidebar_new_dark", "slidebar_new_mid", "slidebar_new_light" } },
		{ "bar", at = { 13.1, 0 }, wide = 4.3, ends = 0.52, handle = true,
			mesh = { "scrollbar_new_dark", "scrollbar_new_mid", "scrollbar_new_light" } },
	},
}
