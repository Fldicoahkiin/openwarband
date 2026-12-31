"""Tests of game_warband.py, with stand-ins for Mod Organizer: python3 extras/mod-organizer/test_game_warband.py

With OPENWARBAND_MODULES, a folder with real modules, their files are arranged as well."""

import enum
import importlib.util
import os
import pathlib
import sys
import tempfile
import types
import unittest

HERE = pathlib.Path(__file__).resolve().parent
EXAMPLES = HERE.parent.parent / "examples" / "changes"


class Tree:
    """A folder as Mod Organizer hands it out, as far as game_warband.py uses it."""

    MERGE = object()

    def __init__(self, name=""):
        self._name, self._parent, self._entries = name, None, []

    def __iter__(self):
        return iter(list(self._entries))

    def name(self):
        return self._name

    def isDir(self):
        return True

    def detach(self):
        self._parent._entries.remove(self)
        self._parent = None

    def clear(self):
        for entry in self:
            entry.detach()

    def _get(self, name):
        return next((entry for entry in self if entry.name().lower() == name.lower()), None)

    def addDirectory(self, path):
        folder = self
        for name in path.split("/"):
            inner = folder._get(name)
            if inner is None:
                inner = Tree(name)
                folder.insert(inner, Tree.MERGE)
            folder = inner
        return folder

    def insert(self, entry, policy):
        assert policy is Tree.MERGE and entry._parent is None
        there = self._get(entry.name())
        if there is None:
            self._entries.append(entry)
            entry._parent = self
        elif there.isDir() and entry.isDir():
            for inner in entry:
                inner.detach()
                there.insert(inner, policy)
        else:
            raise AssertionError(f"two of {entry.name()}")

    def files(self, path=""):
        for entry in self:
            inner = path + entry.name()
            if entry.isDir():
                yield from entry.files(inner + "/")
            else:
                yield inner


class File(Tree):
    def isDir(self):
        return False


def tree(paths):
    root = Tree()
    for path in paths:
        folder, _, name = path.rpartition("/")
        (root.addDirectory(folder) if folder else root).insert(File(name), Tree.MERGE)
    return root


class State(enum.Flag):
    EXISTS = 1
    ACTIVE = 2


class Info:
    def __init__(self, title, binary):
        self.title, self.binary, self.arguments, self.folder = title, binary, "", ""

    def withArgument(self, text):
        self.arguments = text
        return self

    def withWorkingDirectory(self, folder):
        self.folder = folder
        return self


class Folder(str):
    def absolutePath(self):
        return str(self)


class Game:
    def __init__(self):
        self.features = []

    def init(self, organizer):
        self._organizer = organizer
        return True

    def _register_feature(self, feature):
        self.features.append(feature)

    def name(self):
        return self.Name

    def isActive(self):
        return True

    def gameDirectory(self):
        return Folder(self.place)

    def savesDirectory(self):
        return Folder("")


class Save:
    def __init__(self, path):
        self._filepath = path


class Dialogs:
    """Answers what the player is asked, and keeps the question."""

    answer = None
    asked = None
    told = []

    @classmethod
    def getItem(cls, _window, _title, _words, names, usual, _free):
        cls.asked = (list(names), names[usual])
        return (names[usual], True) if cls.answer is None else (cls.answer, bool(cls.answer))

    @classmethod
    def critical(cls, _window, _title, words):
        cls.told.append(words)

    information = warning = critical


def stand_in(name, **parts):
    module = types.ModuleType(name)
    module.__dict__.update(parts)
    module.__path__ = []
    sys.modules[name] = module


def load():
    def result(name):
        return types.SimpleNamespace(name=name)

    checker = type("ModDataChecker", (), {n: result(n) for n in ("VALID", "FIXABLE", "INVALID")})
    types_ = {n: object for n in ("FileTreeEntry", "IOrganizer", "ISaveGame", "MoVariant")}
    setting = lambda key, text, value: types.SimpleNamespace(key=key, text=text, value=value)
    stand_in("mobase", ModDataChecker=checker, IFileTree=Tree, ModState=State, ExecutableInfo=Info, PluginSetting=setting, **types_)
    locale = types.SimpleNamespace(system=lambda: types.SimpleNamespace(name=lambda: "en_US"))
    stand_in("PyQt6")
    stand_in("PyQt6.QtCore", QDir=Folder, QFileInfo=str, QLocale=locale)
    stand_in("PyQt6.QtWidgets", QApplication=types.SimpleNamespace(activeWindow=lambda: None), QInputDialog=Dialogs, QMessageBox=Dialogs)
    stand_in("basic_games")
    stand_in("basic_games.basic_game", BasicGame=Game)
    stand_in("basic_games.basic_features")
    stand_in("basic_games.basic_features.basic_save_game_info", BasicGameSaveGame=Save)
    stand_in("basic_games.games")
    spec = importlib.util.spec_from_file_location("basic_games.games.game_warband", HERE / "game_warband.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


warband = load()


def fixed(paths, modules=("Native", "Prophesy of Pendor")):
    """Where the files of an archive go, or why they go nowhere."""
    checker = warband.WarbandModDataChecker(lambda: modules)
    archive = tree(paths)
    answer = checker.dataLooksValid(archive).name
    if answer != "FIXABLE":
        return answer
    done = checker.fix(archive)
    assert checker.dataLooksValid(done).name == "VALID"
    return sorted(done.files())


class Archives(unittest.TestCase):
    def test_a_large_module_goes_among_the_modules_without_the_folders_around_it(self):
        paths = ["Pendor 3.9.5/readme.txt", "Pendor 3.9.5/Prophesy of Pendor/Module.ini", "Pendor 3.9.5/Prophesy of Pendor/Textures/a.dds"]
        there = ["Modules/Prophesy of Pendor/Module.ini", "Modules/Prophesy of Pendor/Textures/a.dds"]
        self.assertEqual(fixed(paths), there)
        self.assertEqual(fixed(path.split("/", 1)[1] for path in paths), there)

    def test_a_plugin_goes_among_the_plugins(self):
        self.assertEqual(fixed(["moon_guard/changes.lua"]), ["openwarband/plugins/moon_guard/changes.lua"])
        both = ["pack/a/plugin.lua", "pack/a/main.lua", "pack/b/module/one.lua", "pack/look.png"]
        there = ["openwarband/plugins/a/main.lua", "openwarband/plugins/a/plugin.lua", "openwarband/plugins/b/module/one.lua"]
        self.assertEqual(fixed(both), there)

    def test_the_remaster_has_its_own_place(self):
        paths = ["remaster/replace.lua", "remaster/meshes/barrel.glb", "remaster/CREDITS.txt"]
        self.assertEqual(fixed(paths), sorted(f"openwarband/plugins/remaster/{path}" for path in paths))
        self.assertEqual(fixed(["chairs/remaster/replace.lua"]), ["openwarband/plugins/chairs/remaster/replace.lua"])

    def test_files_for_a_module_go_into_the_one_that_is_named(self):
        self.assertEqual(fixed(["Modules/Native/item_kinds1.txt", "readme.txt"]), "VALID")
        self.assertEqual(fixed(["mod/Modules/Native/item_kinds1.txt", "mod/read me.txt"]), ["Modules/Native/item_kinds1.txt", "read me.txt"])
        self.assertEqual(fixed(["Better swords/native/Textures/sword.dds"]), ["Modules/native/Textures/sword.dds"])
        # Only the name of a folder around a plugin.
        self.assertEqual(fixed(["Native/moon/changes.lua"]), ["openwarband/plugins/moon/changes.lua"])

    def test_what_is_not_clear_is_left_to_the_player(self):
        unclear = {
            "for which module": ["Textures/sword.dds", "item_kinds1.txt"],
            "for one that is not there": ["Brytenwalda/Textures/sword.dds"],
            "a module without a name": ["module.ini", "troops.txt"],
            "a plugin without a name": ["changes.lua"],
            "a name that the engine does not take": ["Moon Guard/changes.lua"],
            "one of two": ["light/Native/troops.txt", "dark/Native/troops.txt"],
            "something more": ["moon/changes.lua", "item_kinds1.txt"],
            "a program": ["patch/mb_warband.exe"],
            "nothing": ["readme.txt"],
        }
        for what, paths in unclear.items():
            with self.subTest(what):
                self.assertEqual(fixed(paths), "INVALID")

    def test_our_own_examples_are_recognized(self):
        for example in EXAMPLES.iterdir():
            files = [path.relative_to(EXAMPLES).as_posix() for path in example.rglob("*") if path.is_file()]
            self.assertEqual(fixed(files), sorted(f"openwarband/plugins/{file}" for file in files))

    @unittest.skipUnless("OPENWARBAND_MODULES" in os.environ, "needs OPENWARBAND_MODULES")
    def test_real_modules_keep_all_their_files(self):
        for module in pathlib.Path(os.environ["OPENWARBAND_MODULES"]).iterdir():
            real = module.resolve()
            files = [f"{module.name}/{path.relative_to(real).as_posix()}" for path in real.rglob("*") if path.is_file()]
            with self.subTest(module.name):
                there = sorted(f"Modules/{file}" for file in files)
                self.assertEqual(fixed([f"{module.name} 1.0/{file}" for file in files], ()), there)
                # The same without its module.ini is something that is laid over it.
                part = [file for file in files if not file.lower().endswith("/module.ini")]
                self.assertEqual(fixed(part, ()), "INVALID")
                self.assertEqual(len(fixed(part, [module.name])), len(part))
                self.assertGreater(len(files), 100)


class Organizer:
    """A folder with the game, mods and profiles."""

    def __init__(self, base):
        self.base, self.mods, self.profile = base, [], "Default"
        self.values = {"openwarband": "", "ask": True}
        self.handlers = {}

    def add(self, name, *files, on=True):
        for file in files:
            path = self.base / "mods" / name / file
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("")
        self.mods.append((name, on))

    def modList(self):
        return self

    def allModsByProfilePriority(self):
        return [name for name, _ in self.mods]

    def state(self, name):
        return State.EXISTS | State.ACTIVE if dict(self.mods)[name] else State.EXISTS

    def getMod(self, name):
        return Folder(self.base / "mods" / name)

    def modsPath(self):
        return str(self.base / "mods")

    def overwritePath(self):
        return str(self.base / "overwrite")

    def basePath(self):
        return str(self.base)

    def profileName(self):
        return self.profile

    def profilePath(self):
        return str(self.base / "profiles" / self.profile)

    def pluginSetting(self, _plugin, key):
        return self.values[key]

    def onAboutToRun(self, handler):
        self.handlers["run"] = handler

    def onPluginSettingChanged(self, handler):
        self.handlers["setting"] = handler


class Starts(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.base = pathlib.Path(folder.name).resolve()
        self.game = warband.WarbandGame()
        self.game.place = self.base / "game"
        for file in ["mb_warband.exe", "Modules/Native/module.ini", "openwarband/openwarband-window.exe", "openwarband/openwarband.exe"]:
            path = self.game.place / file
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("")
        self.organizer = Organizer(self.base)
        self.game.init(self.organizer)
        Dialogs.answer, Dialogs.asked, Dialogs.told = None, None, []

    def start(self, title="OpenWarband"):
        """What the engine is told, or None if it does not start."""
        info = next(info for info in self.game.executables() if info.title == title)
        if not self.organizer.handlers["run"](info.binary, Folder(info.folder), info.arguments):
            return None
        file = info.arguments.split('--arguments "')[1].split('"')[0]
        lines = pathlib.Path(file).read_text(encoding="utf-8").splitlines()
        return {name.removeprefix("--"): value for name, value in zip(lines[::2], lines[1::2])}

    def order(self, told):
        text = pathlib.Path(told["setups"], told["module"], told["setup"], "plugins.txt").read_text(encoding="utf-8")
        return [line[2:] for line in text.splitlines() if line.startswith("+ ")]

    def test_the_engine_gets_the_module_and_the_plugins_in_the_order_of_the_mods(self):
        self.organizer.add("Pendor", "Modules/Prophesy of Pendor/module.ini")
        self.organizer.add("Moon", "openwarband/plugins/moon/changes.lua", "openwarband/plugins/a/changes.lua")
        self.organizer.add("Off", "openwarband/plugins/off/changes.lua", on=False)
        self.organizer.add("Bow", "openwarband/plugins/bow/changes.lua")
        self.organizer.add("Moon, better", "openwarband/plugins/moon/module/more.lua")
        told = self.start()
        self.assertEqual(told["game"], str(self.game.place))
        self.assertEqual(told["module"], "Prophesy of Pendor")
        self.assertEqual(told["plugins"], str(self.game.place / "openwarband/plugins"))
        self.assertEqual(self.order(told), ["a", "bow", "moon"])
        self.organizer.mods.reverse()
        self.assertEqual(self.order(self.start()), ["bow", "a", "moon"])
        # Nothing has come into the folder of the game.
        self.assertEqual(warband.folders(self.game.place / "openwarband"), [])

    def test_the_player_chooses_the_module_and_the_profile_remembers_it(self):
        self.organizer.add("Pendor", "Modules/Prophesy of Pendor/module.ini")
        Dialogs.answer = "Native"
        self.assertEqual(self.start()["module"], "Native")
        self.assertEqual(Dialogs.asked, (["Native", "Prophesy of Pendor"], "Prophesy of Pendor"))
        Dialogs.answer = None
        self.assertEqual(self.start()["module"], "Native")
        # Whoever looks at the conflicts is not asked, and nobody is who does not want to be.
        Dialogs.asked = None
        self.assertEqual(self.start("OpenWarband: conflicts")["module"], "Native")
        self.organizer.values["ask"] = False
        self.assertEqual(self.start()["module"], "Native")
        self.assertIsNone(Dialogs.asked)
        self.organizer.values["ask"], Dialogs.answer = True, ""
        self.assertIsNone(self.start())

    def test_another_profile_has_other_plugins_and_saved_games(self):
        self.organizer.add("Moon", "openwarband/plugins/moon/changes.lua")
        first = self.start()
        saves = pathlib.Path(self.game.savesDirectory())
        self.assertEqual(saves, pathlib.Path(first["setups"], "Native", "MO2 Default", "saves"))
        saves.mkdir()
        (saves / "one.save").write_text('{"title":"Harold","hours":49.5}\n{}')
        (saves / "odd.save").write_text("nothing")
        titles = sorted(save.getName() for save in self.game.listSaves(Folder(saves)))
        self.assertEqual(titles, ["Harold, day 3", "odd"])
        self.organizer.profile, self.organizer.mods = "Second: 中文", [("Moon", False)]
        second = self.start()
        self.assertEqual(second["setup"], "MO2 Second_ 中文")
        self.assertEqual((self.order(first), self.order(second)), (["moon"], []))
        self.assertEqual(self.game.listSaves(self.game.savesDirectory()), [])

    def test_a_profile_with_another_name_keeps_its_saved_games(self):
        old = pathlib.Path(self.start()["setups"], "Native", "MO2 Default", "saves", "one.save")
        old.parent.mkdir()
        old.write_text("")
        os.rename(self.base / "profiles" / "Default", self.base / "profiles" / "Pendor")
        self.organizer.profile = "Pendor"
        told = self.start()
        self.assertTrue(pathlib.Path(told["setups"], "Native", "MO2 Pendor", "saves", "one.save").is_file())

    def test_programs_are_listed_if_they_are_there(self):
        titles = lambda: [info.title for info in self.game.executables()]
        self.assertEqual(titles(), ["OpenWarband", "OpenWarband: conflicts", "Mount & Blade: Warband"])
        (self.game.place / "mb_warband_wse2_x64.exe").write_text("")
        self.organizer.values["openwarband"] = str(self.base)
        self.assertEqual(titles(), ["Mount & Blade: Warband", "WSE2"])
        self.organizer.handlers["setting"](self.game.name(), "openwarband", "", str(self.base))
        self.assertIn("There is no", Dialogs.told[-1])
        (self.base / "openwarband-window.exe").write_text("")
        for given in [self.base, self.base / "openwarband-window.exe"]:
            self.organizer.values["openwarband"] = f'"{given}"'
            self.assertEqual(titles(), ["OpenWarband", "Mount & Blade: Warband", "WSE2"])

    def test_other_programs_start_as_they_are(self):
        self.assertTrue(self.organizer.handlers["run"](str(self.game.place / "mb_warband.exe"), Folder(""), ""))
        self.assertFalse((self.base / "openwarband").exists())

    def test_names_of_profiles_that_the_engine_does_not_take_are_changed(self):
        self.assertEqual(warband.setup_name('a<b>|"c"?*'), "MO2 a_b___c___")
        self.assertEqual(warband.setup_name(" ...") , "MO2")
        self.assertLessEqual(len(warband.setup_name("中" * 60).encode()), 100)


if __name__ == "__main__":
    unittest.main()
