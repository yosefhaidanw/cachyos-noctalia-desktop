#!/usr/bin/python3
"""A made-up BlueZ for tests and pictures, on a bus of its own (never the system's).

  bluez.py <bus address> <scene.json>

The scene: {"adapter": {"Powered": true, ...} (or null: the PC has none), "devices": [{"addr", "name",
"icon", "paired", "connected", "battery", "found": it shows only when somebody looks, "ask":
"none|confirm|display|pin|passkey|authorize|stranger" (another device asks instead), "fail":
"connect|pair|vanish", "slow": milliseconds, "code": what is typed on it}]}

What it was asked is printed, one JSON object a line. As the real one (src/agent.c, src/adapter.c,
src/device.c) it forgets the agent, the search and the pairing of a program that leaves the bus.
Needs dbus-python and PyGObject. To see it in the app: DBUS_SYSTEM_BUS_ADDRESS=<bus address>.
"""
import json
import sys

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

ADDRESS, SCENE = sys.argv[1], json.load(open(sys.argv[2], encoding="utf-8"))
if "/run/dbus/" in ADDRESS or "/run/user/" in ADDRESS:
    sys.exit("this is a bus that is in use: start one for the test")
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.bus.BusConnection(ADDRESS)

ADAPTER, DEVICE, BATTERY = "org.bluez.Adapter1", "org.bluez.Device1", "org.bluez.Battery1"
MANAGER, PROPS, OBJECTS = "org.bluez.AgentManager1", "org.freedesktop.DBus.Properties", "org.freedesktop.DBus.ObjectManager"
HCI = "/org/bluez/hci0"
objects, agents, looking, pairing = {}, {}, set(), {}


def log(what, **more):
    print(json.dumps({"call": what, **more}), flush=True)


class Fault(dbus.DBusException):
    def __init__(self, name, text=""):
        super().__init__(text or name)
        self._dbus_error_name = "org.bluez.Error." + name


class Thing(dbus.service.Object):
    def __init__(self, path, props):
        self.path, self.props = path, props
        super().__init__(bus, path)
        objects[path] = self

    @dbus.service.method(PROPS, in_signature="ssv")
    def Set(self, iface, key, value):
        log("Set", path=self.path, key=str(key), value=bool(value))
        self.put(iface, key, value)

    def put(self, iface, key, value):
        self.props[iface][key] = value
        self.PropertiesChanged(iface, {key: value}, [])
        if iface == ADAPTER and key == "Powered":
            self.put(ADAPTER, "PowerState", "on" if value else "off")
            for o in list(objects.values()):
                if not value and o.props.get(DEVICE, {}).get("Connected"):
                    o.put(DEVICE, "Connected", False)

    @dbus.service.signal(PROPS, signature="sa{sv}as")
    def PropertiesChanged(self, iface, changed, gone):
        pass


class Root(dbus.service.Object):
    @dbus.service.method(OBJECTS, out_signature="a{oa{sa{sv}}}")
    def GetManagedObjects(self):
        return dbus.Dictionary({dbus.ObjectPath(p): o.props for p, o in objects.items()}, signature="oa{sa{sv}}")

    @dbus.service.signal(OBJECTS, signature="oa{sa{sv}}")
    def InterfacesAdded(self, path, ifaces):
        pass

    @dbus.service.signal(OBJECTS, signature="oas")
    def InterfacesRemoved(self, path, ifaces):
        pass


class Adapter(Thing):
    @dbus.service.method(ADAPTER, sender_keyword="who")
    def StartDiscovery(self, who=None):
        log("StartDiscovery")
        if not self.props[ADAPTER]["Powered"]:
            raise Fault("NotReady")
        looking.add(who)
        self.put(ADAPTER, "Discovering", True)
        for i, d in enumerate(x for x in SCENE["devices"] if x.get("found")):
            GLib.timeout_add(100 * (i + 1), lambda d=d: add(d) if looking else None)

    @dbus.service.method(ADAPTER, sender_keyword="who")
    def StopDiscovery(self, who=None):
        log("StopDiscovery")
        if who not in looking:
            raise Fault("Failed", "No discovery started")
        self.end(who)

    def end(self, who):
        looking.discard(who)
        if not looking:
            self.put(ADAPTER, "Discovering", False)

    @dbus.service.method(ADAPTER, in_signature="o")
    def RemoveDevice(self, path):
        log("RemoveDevice", path=str(path))
        if str(path) not in objects:
            raise Fault("DoesNotExist")
        drop(str(path))


class Device(Thing):
    def later(self, ok, bad, what, done):
        def go():
            fail = self.scene.get("fail")
            if fail == "vanish":
                drop(self.path)
                bad(Fault("Failed", "gone"))
            elif fail == what:
                bad(Fault("Failed" if what == "connect" else "AuthenticationFailed"))
            else:
                done()
                ok()
        GLib.timeout_add(self.scene.get("slow", 50), go)

    @dbus.service.method(DEVICE, async_callbacks=("ok", "bad"))
    def Connect(self, ok, bad):
        log("Connect", path=self.path)
        self.later(ok, bad, "connect", lambda: self.put(DEVICE, "Connected", True))

    @dbus.service.method(DEVICE)
    def Disconnect(self):
        log("Disconnect", path=self.path)
        self.put(DEVICE, "Connected", False)

    @dbus.service.method(DEVICE)
    def CancelPairing(self):
        log("CancelPairing", path=self.path)
        if self.path not in pairing:
            raise Fault("DoesNotExist")
        self.finish(Fault("AuthenticationCanceled"))

    def finish(self, fault=None):
        _, ok, bad = pairing.pop(self.path, (None, None, None))
        if bad and fault:
            bad(fault)
        elif ok:
            ok()

    @dbus.service.method(DEVICE, async_callbacks=("ok", "bad"), sender_keyword="who")
    def Pair(self, ok, bad, who=None):
        ask = self.scene.get("ask", "none")
        log("Pair", path=self.path, own_agent=who in agents)
        pairing[self.path] = (who, ok, bad)

        def paired():
            for k in ("Paired", "Bonded", "Connected"):
                self.put(DEVICE, k, True)

        def yes(*code):
            log("yes", code=str(code[0]) if code else "")
            if code and str(code[0]) != self.scene.get("code"):
                return self.finish(Fault("AuthenticationFailed"))
            self.later(self.finish, self.finish, "pair", paired)

        def no(e):
            log("no", error=e.get_dbus_name())
            self.finish(Fault("AuthenticationRejected"))

        if ask == "none":
            return self.later(self.finish, self.finish, "pair", paired)
        if who not in agents:
            return self.finish(Fault("AuthenticationFailed", "no agent"))
        agent = dbus.Interface(bus.get_object(who, agents[who], introspect=False), "org.bluez.Agent1")
        me, more = dbus.ObjectPath(self.path), {"reply_handler": yes, "error_handler": no, "timeout": 60}
        log("asked", question=ask)
        if ask == "confirm":
            agent.RequestConfirmation(me, dbus.UInt32(4711), **more)
        elif ask == "display":
            agent.DisplayPasskey(me, dbus.UInt32(4711), dbus.UInt16(0), **more)
        elif ask == "pin":
            agent.RequestPinCode(me, **more)
        elif ask == "passkey":
            agent.RequestPasskey(me, **more)
        elif ask == "authorize":
            agent.AuthorizeService(me, "0000110b-0000-1000-8000-00805f9b34fb", **more)
        elif ask == "stranger":
            agent.RequestAuthorization(dbus.ObjectPath(HCI + "/dev_00_00_5E_00_53_FF"), **more)


class Bluez(dbus.service.Object):
    @dbus.service.method(MANAGER, in_signature="os", sender_keyword="who")
    def RegisterAgent(self, path, capability, who=None):
        log("RegisterAgent", capability=str(capability))
        if who in agents:
            raise Fault("AlreadyExists")
        agents[who] = path

    @dbus.service.method(MANAGER, in_signature="o", sender_keyword="who")
    def UnregisterAgent(self, path, who=None):
        log("UnregisterAgent")
        if agents.pop(who, None) is None:
            raise Fault("DoesNotExist")

    @dbus.service.method(MANAGER, in_signature="o")
    def RequestDefaultAgent(self, path):
        log("RequestDefaultAgent")


def add(d):
    path = f"{HCI}/dev_" + d["addr"].replace(":", "_")
    if path in objects:
        return
    paired = bool(d.get("paired"))
    p = {"Address": d["addr"], "Alias": d.get("name", d["addr"].replace(":", "-")), "Paired": paired, "Bonded": paired, "Trusted": paired, "Connected": bool(d.get("connected")), "Adapter": dbus.ObjectPath(HCI)}
    p.update({k: v for k, v in (("Name", d.get("name")), ("Icon", d.get("icon"))) if v})
    props = {DEVICE: dbus.Dictionary(p, signature="sv")}
    if d.get("battery") is not None:
        props[BATTERY] = dbus.Dictionary({"Percentage": dbus.Byte(d["battery"])}, signature="sv")
    Device(path, props).scene = d
    root.InterfacesAdded(path, props)


def drop(path):
    o = objects.pop(path, None)
    if o:
        o.remove_from_connection()
        root.InterfacesRemoved(path, list(o.props))


def left(name, old, new):
    """A program left the bus: what was its own goes with it."""
    if new:
        return
    if agents.pop(old, None):
        log("gone: agent")
    if old in looking:
        log("gone: search")
        objects[HCI].end(old)
    for path in [p for p, x in pairing.items() if x[0] == old]:
        log("gone: pairing")
        pairing.pop(path)


root, bluez = Root(bus, "/"), Bluez(bus, "/org/bluez")
if SCENE.get("adapter") is not None:
    a = {"Address": "00:00:5E:00:53:01", "Alias": "pc", "Powered": True, "PowerState": "on", "Discovering": False, **SCENE["adapter"]}
    Adapter(HCI, {ADAPTER: dbus.Dictionary(a, signature="sv")})
for device in SCENE["devices"]:
    if not device.get("found"):
        add(device)
bus.add_signal_receiver(left, "NameOwnerChanged", "org.freedesktop.DBus", "org.freedesktop.DBus")
name = dbus.service.BusName("org.bluez", bus)
log("ready")
GLib.MainLoop().run()
