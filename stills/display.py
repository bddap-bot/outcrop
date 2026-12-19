"""Writes a still's denoised light as a picture through Blender's view transform.

blender -b --factory-startup --python-exit-code 1 -P stills/display.py -- <shot> <in.hdr> <out.png>
"""

import os
import sys

import bpy

sys.path.insert(0, os.path.dirname(__file__))
import shots  # noqa: E402

name, src, out = sys.argv[sys.argv.index("--") + 1 :][:3]
grade = shots.SHOTS[name].get("grade", {})
s = bpy.context.scene
s.view_settings.view_transform = "AgX"
s.view_settings.look = grade.get("look", "AgX - Base Contrast")
s.view_settings.exposure = grade.get("exposure", 0.0)
s.render.image_settings.file_format = "PNG"
s.render.image_settings.color_depth = "16"
s.render.image_settings.color_mode = "RGB"
img = bpy.data.images.load(src)
img.save_render(out, scene=s)
