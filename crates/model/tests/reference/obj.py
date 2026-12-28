"""Writes a GLB file as OBJ with materials and images, by trimesh: <https://trimesh.org>.

python -I obj.py <file> <folder>
"""

import sys

import trimesh

meshes = trimesh.load(sys.argv[1], force="scene").dump()
# trimesh counts texture coordinates wrong behind a mesh that has none.
meshes.sort(key=lambda mesh: getattr(mesh.visual, "uv", None) is None)
trimesh.Scene(meshes).export(sys.argv[2] + "/model.obj", include_normals=True)
