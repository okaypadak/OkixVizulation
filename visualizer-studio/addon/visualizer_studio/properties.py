"""Blender PropertyGroups for VPF v1.0 scene, binding, and effect authoring."""

try:
    import bpy  # type: ignore[import-not-found]
    from bpy.props import (  # type: ignore[import-not-found]
        BoolProperty,
        CollectionProperty,
        EnumProperty,
        FloatProperty,
        FloatVectorProperty,
        IntProperty,
        StringProperty,
    )
    from bpy.types import PropertyGroup  # type: ignore[import-not-found]

    _HAS_BPY = True
except ImportError:
    _HAS_BPY = False
    PropertyGroup = object  # type: ignore[misc,assignment]


if _HAS_BPY:
    class VizBindingItem(PropertyGroup):
        binding_id: StringProperty(name="ID", default="binding")
        target_kind: EnumProperty(
            name="Target",
            items=[("node", "Node", ""), ("effect", "Effect", "")],
            default="node",
        )
        effect_id: StringProperty(name="Effect ID", default="")
        property_name: EnumProperty(
            name="Property",
            items=[
                ("scale.uniform", "Scale Uniform", ""),
                ("rotation.x", "Rotation X", ""),
                ("rotation.y", "Rotation Y", ""),
                ("rotation.z", "Rotation Z", ""),
                ("translation.x", "Translation X", ""),
                ("translation.y", "Translation Y", ""),
                ("translation.z", "Translation Z", ""),
                ("material.emissionMultiplier", "Emission Multiplier", ""),
                ("light.intensityMultiplier", "Light Intensity Multiplier", ""),
                ("spawnRate", "Spawn Rate", ""),
            ],
            default="scale.uniform",
        )
        input_signal: EnumProperty(
            name="Audio Input",
            items=[
                ("audio.sub", "Sub (20-60 Hz)", ""),
                ("audio.bass", "Bass (60-250 Hz)", ""),
                ("audio.lowMid", "Low Mid (250-500 Hz)", ""),
                ("audio.mid", "Mid (500-2000 Hz)", ""),
                ("audio.highMid", "High Mid (2-6 kHz)", ""),
                ("audio.high", "High (6-16 kHz)", ""),
                ("audio.rms", "RMS", ""),
                ("audio.kick", "Kick Transient", ""),
                ("audio.onset", "Onset Transient", ""),
            ],
            default="audio.bass",
        )
        mode: EnumProperty(
            name="Mode",
            items=[("set", "Set", ""), ("add", "Add", ""), ("multiply", "Multiply", "")],
            default="multiply",
        )
        input_min: FloatProperty(name="Input Min", default=0.0, min=0.0, max=1.0)
        input_max: FloatProperty(name="Input Max", default=1.0, min=0.0, max=1.0)
        output_min: FloatProperty(name="Output Min", default=1.0)
        output_max: FloatProperty(name="Output Max", default=1.35)
        curve: EnumProperty(
            name="Curve",
            items=[
                ("linear", "Linear", ""),
                ("ease_in", "Ease In", ""),
                ("ease_out", "Ease Out", ""),
                ("smoothstep", "Smoothstep", ""),
            ],
            default="ease_out",
        )
        attack_ms: FloatProperty(name="Attack (ms)", default=25.0, min=0.0, max=10000.0)
        release_ms: FloatProperty(name="Release (ms)", default=180.0, min=0.0, max=10000.0)

    class VizEffectItem(PropertyGroup):
        effect_id: StringProperty(name="Effect ID", default="halo")
        effect_type: EnumProperty(
            name="Type",
            items=[("particle.ring@1", "Particle Ring v1", "")],
            default="particle.ring@1",
        )
        radius: FloatProperty(name="Radius", default=1.2, min=0.01, max=100.0)
        capacity: IntProperty(name="Capacity", default=20000, min=1, max=200000)
        spawn_rate: FloatProperty(name="Spawn Rate", default=100.0, min=0.0, max=100000.0)
        lifetime_seconds: FloatProperty(name="Lifetime (s)", default=2.0, min=0.01, max=60.0)
        speed: FloatProperty(name="Speed", default=0.8, min=0.0, max=100.0)
        size: FloatProperty(name="Size", default=0.025, min=0.001, max=10.0)
        color_linear: FloatVectorProperty(
            name="Color (Linear)", size=3, default=(0.05, 0.5, 1.0), min=0.0, max=16.0
        )

    class VizSceneSettings(PropertyGroup):
        project_id: StringProperty(name="ID", default="untitled-scene")
        revision: StringProperty(name="Revision", default="1.0.0")
        title: StringProperty(name="Title", default="Untitled Scene")
        description: StringProperty(name="Description", default="")
        duration_seconds: FloatProperty(name="Duration (s)", default=16.0, min=0.1, max=3600.0)
        loop: BoolProperty(name="Loop", default=True)
        background_linear: FloatVectorProperty(
            name="Background (Linear)", size=3, default=(0.002, 0.003, 0.009), min=0.0, max=16.0
        )
        exposure_ev: FloatProperty(name="Exposure (EV)", default=0.0, min=-8.0, max=8.0)
        tone_mapping: EnumProperty(
            name="Tone Mapping",
            items=[("aces_fitted", "ACES Fitted", ""), ("neutral", "Neutral", "")],
            default="aces_fitted",
        )
        bloom_enabled: BoolProperty(name="Bloom", default=True)
        bloom_intensity: FloatProperty(name="Bloom Intensity", default=0.25, min=0.0, max=1.0)
        sensitivity: FloatProperty(name="Sensitivity", default=1.0, min=0.0, max=4.0)
        seed: IntProperty(name="Seed", default=42, min=0)
        export_path: StringProperty(name="Export Path", default="//dist/scene.viz", subtype="FILE_PATH")

    _CLASSES = (VizBindingItem, VizEffectItem, VizSceneSettings)


def register() -> None:
    if not _HAS_BPY:
        return
    for cls in _CLASSES:
        bpy.utils.register_class(cls)
    bpy.types.Scene.viz_settings = bpy.props.PointerProperty(type=VizSceneSettings)
    bpy.types.Object.viz_id = bpy.props.StringProperty(name="Viz UUID", default="")
    bpy.types.Object.viz_export = bpy.props.BoolProperty(name="Export to .viz", default=True)
    bpy.types.Object.viz_bindings = bpy.props.CollectionProperty(type=VizBindingItem)
    bpy.types.Object.viz_effects = bpy.props.CollectionProperty(type=VizEffectItem)


def unregister() -> None:
    if not _HAS_BPY:
        return
    for attr in ("viz_effects", "viz_bindings", "viz_export", "viz_id"):
        if hasattr(bpy.types.Object, attr):
            delattr(bpy.types.Object, attr)
    if hasattr(bpy.types.Scene, "viz_settings"):
        del bpy.types.Scene.viz_settings
    for cls in reversed(_CLASSES):
        bpy.utils.unregister_class(cls)
