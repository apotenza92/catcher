"""Blender 5.2: blender -b -t 6 -P scripts/model-icon.py -- 1024"""
import bpy as b
from mathutils import Vector as V
from math import sin, cos, pi, sqrt, radians
from pathlib import Path
import sys

root = Path(__file__).resolve().parents[1]
size = int(sys.argv[-1]) if '--' in sys.argv else 384
b.ops.wm.read_factory_settings(use_empty=True)
scene = b.context.scene
scene.render.engine = 'CYCLES'
scene.cycles.samples = 12 if size < 1024 else 48
scene.cycles.use_denoising = True
scene.render.resolution_x = scene.render.resolution_y = size
scene.render.resolution_percentage = 100
scene.render.film_transparent = True
scene.render.image_settings.color_mode = 'RGBA'
scene.view_settings.view_transform = 'AgX'
scene.view_settings.look = 'AgX - Medium High Contrast'
scene.world = b.data.worlds.new('Studio')
scene.world.color = (.42,.47,.58)
b.ops.object.camera_add(location=(0,0,160))
scene.camera = b.context.object
scene.camera.data.type = 'ORTHO'
scene.camera.data.ortho_scale = 100
scene.camera.data.clip_end = 500

def light(pos, power, width, color):
    b.ops.object.light_add(type='AREA', location=pos)
    o = b.context.object
    o.rotation_euler = (-V(pos)).to_track_quat('-Z','Y').to_euler()
    o.data.energy, o.data.shape, o.data.size, o.data.color = power, 'DISK', width, color

light((-45,65,90), 140000, 80, (1,.92,.8))
light((65,30,15), 95000, 55, (.62,.85,1))
light((-15,-55,45), 39000, 45, (.63,.78,1))

def mat(name, rgb, metal=0, rough=.38):
    m = b.data.materials.new(name)
    m.use_nodes = True
    node = m.node_tree.nodes.get('Principled BSDF')
    node.inputs['Base Color'].default_value = (*rgb,1)
    node.inputs['Metallic'].default_value = metal
    node.inputs['Roughness'].default_value = rough
    return m

silver = mat('Satin nickel',(.79,.85,.88),.56,.27)
brass = mat('Brass',(.9,.51,.17),.65,.28)
wood = mat('Walnut',(.31,.115,.045),.05)
silk = mat('Deep teal',(.014,.145,.17))
cord = mat('Woven silk',(.22,.74,.74),.18)
ink = mat('Graphite',(.012,.015,.021))
amber = mat('Copper',(1,.155,.008),.14)
honey = mat('Amber',(1,.38,.02),.1)
ivory = mat('Ivory',(.98,.88,.65))

def tube(name, points, radius, material, loop=False):
    c = b.data.curves.new(name,'CURVE')
    c.dimensions='3D'
    c.bevel_depth=radius
    c.bevel_resolution=4
    c.use_fill_caps=True
    s=c.splines.new('POLY')
    s.points.add(len(points)-1)
    for p, pos in zip(s.points,points):
        p.co=(*pos,1)
    s.use_cyclic_u=loop
    obj=b.data.objects.new(name,c)
    scene.collection.objects.link(obj)
    c.materials.append(material)
    return obj

def shape(name, points, faces, material):
    mesh=b.data.meshes.new(name)
    mesh.from_pydata(points,[],faces)
    mesh.update()
    obj=b.data.objects.new(name,mesh)
    scene.collection.objects.link(obj)
    mesh.materials.append(material)
    for face in mesh.polygons:
        face.use_smooth=True
    return obj

# Local coordinates around the hoop. The handle follows the hoop's major axis.
centre=V((4,10,0))
u=V((1,1,0)).normalized()
axis=V((.625,-.625,-.42)).normalized()
v=u.cross(axis)
def basket(t, angle, inset=0):
    r=24*sqrt(max(0,1-t*t))*(1-.10*t)-inset
    return centre+axis*43*t + (u*cos(angle)+v*sin(angle))*r

tube('Hoop',[basket(0,i*pi/96) for i in range(192)],2.35,silver,True)
def shaft(a,z,r,m):
    tube('Handle',[centre-u*a,centre-u*z],r,m)
shaft(23,55,2.25,silver)
shaft(29,54,3.25,wood)
for a,z in [(26,30),(53,55),(31,31.6),(51.5,52.1)]:
    shaft(a,z,3.35,brass)
b.ops.mesh.primitive_uv_sphere_add(radius=3.28,location=centre-u*54)
b.context.object.data.materials.append(wood)

n=96
points=[basket(sin(j*pi/128),i*2*pi/n) for j in range(65) for i in range(n)]
faces=[(j*n+i,j*n+(i+1)%n,(j+1)*n+(i+1)%n,(j+1)*n+i) for i in range(n) for j in range(64)]
shape('Net lining',points,faces,silk)
for i in range(10):
    for direction in [-1,1]:
        tube('Diamond weave',[basket(sin(j*pi/200),i*pi/5+direction*j*.022) for j in range(101)],.68,cord)

# Angled wings with a dark border, raised copper panels and pale marginal spots.
def wing(x,y,z=0):
    a=radians(27)
    return V((-22+x*cos(a)-y*sin(a),23+x*sin(a)+y*cos(a),8+abs(x)*.36+z))
def patch(side, outline, m, h):
    path=[]
    for i,p in enumerate(outline):
        a,b0,c,d=[outline[k%len(outline)] for k in [i-1,i,i+1,i+2]]
        for j in range(8):
            t=j/8
            x,y=[.5*(2*q+(r-p)*t+(2*p-5*q+4*r-s)*t*t+(-p+3*q-3*r+s)*t*t*t) for p,q,r,s in zip(a,b0,c,d)]
            path.append(wing(side*x,y,h))
    shape('Wing',path,[tuple(range(len(path)))],m)
for side in [-1,1]:
    patch(side,[(0,1),(7,9),(14,11),(14,5),(10,-1),(4,-2),(0,-2)],ink,0)
    patch(side,[(0,0),(9,1),(11,-4),(6,-10),(2,-8)],ink,.15)
    patch(side,[(1,1),(7,7),(11,8),(10,3),(8,.5),(1,-1)],amber,.35)
    patch(side,[(1,-1),(8,-.4),(9,-4),(5,-8),(2,-6)],honey,.42)
    for x,y in [(12.6,8.8),(12.4,6.1),(11.5,3.6),(8,-7.2),(6,-8.7)]:
        b.ops.mesh.primitive_uv_sphere_add(radius=.6,location=wing(x*side,y,.32))
        b.context.object.data.materials.append(ivory)
    tube('Antenna',[wing(side*(1+3*(i/20)**2),3+i*.3,1) for i in range(21)],.25,ivory)
tube('Thorax',[wing(0,-6,1),wing(0,4,1)],1.25,ink)
b.ops.mesh.primitive_uv_sphere_add(radius=1.35,location=wing(0,4,1))
b.context.object.data.materials.append(ink)
(root/'target').mkdir(exist_ok=True)
scene.render.filepath=str(root/'target'/'net-render.png')
b.ops.wm.save_as_mainfile(filepath=str(root/'target'/'Catcher.blend'))
b.ops.render.render(write_still=True)
