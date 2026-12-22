"""Blender 5.2: blender -b -t 6 -P scripts/model-icon.py -- 1024"""
import bpy as b
from mathutils import Vector as V
from math import sin, cos, pi, radians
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
scene.world.color = (.30,.34,.39)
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

light((-40,60,95), 188000, 95, (1,.94,.86))
light((65,-28,65), 48000, 95, (.83,.91,1))
light((0,65,-40), 48000, 65, (1,.91,.8))

def mat(name, color, metal=0, rough=.38):
    rgb = tuple((int(color[i:i+2], 16) / 255)**2.2 for i in (0, 2, 4))
    m = b.data.materials.new(name)
    m.use_nodes = True
    node = m.node_tree.nodes.get('Principled BSDF')
    node.inputs['Base Color'].default_value = (*rgb,1)
    node.inputs['Metallic'].default_value = metal
    node.inputs['Roughness'].default_value = rough
    return m

frame = mat('Bronzed rim','564634',.43,.32)
brass = mat('Antique gold','a57740',.43,.33)
wood = mat('Walnut','815335',.2,.32)
cord = mat('Linen','66513c',.14,.44)
ink = mat('Bronze','322815',.28,.43)
amber = mat('Copper silk','b35319',.2,.39)
honey = mat('Burnished copper','89330d',.16,.42)
vein = mat('Wing veins','68290d',.2,.43)
edge = mat('Gilded edges','fdbb6f',.45,.34)

def tube(name, points, radius, material, loop=False):
    c = b.data.curves.new(name,'CURVE')
    c.dimensions='3D'
    c.bevel_depth=radius * (1.1 if name in ("Vein","Leading edge","Margin","Antenna") else 1)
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
centre=V((4,6,0))
u=V((cos(radians(48)),sin(radians(48)),0))
axis=V((u.y,-u.x,-.45/.625/2**.5)).normalized()
v=u.cross(axis)
def basket(t, angle):
    r=24 * max(0,1-t*t)**.55 * (1-.2*t)
    sag=V((sin(radians(3))-.1*cos(radians(3)), -cos(radians(3))-.1*sin(radians(3)), 0))
    return centre + axis*41*t + (u*cos(angle)+v*sin(angle))*r + sag*7*t*t

tube('Hoop',[basket(0,i*pi/96) for i in range(192)],2.35,frame,True)
def shaft(a,z,r,m):
    tube('Handle',[centre-u*a,centre-u*z],r,m)
shaft(23,55,2.25,frame)
shaft(29,54,3.25,wood)
for a,z in [(26,30),(53,55),(31,31.6),(51.5,52.1)]:
    shaft(a,z,3.35,brass)
b.ops.mesh.primitive_uv_sphere_add(radius=3.24,location=centre-u*54.8)
b.context.object.data.materials.append(brass)

# The background shows through the open weave, including inside the hoop.
for strand in range(10):
    a = strand*pi/5
    tube('Cord',[basket(sin(pi*j/200),a) for j in range(101)],.54,cord)
    radial = u*cos(a)+v*sin(a)
    tube('Binding',[basket(0,a)+2.42*(radial*cos(k*pi/16)+axis*sin(k*pi/16))
                    for k in range(32)],.34,cord,True)
for layer in range(1,4):
    tube('Cord',[basket(sin(layer*pi/8),j*pi/60) for j in range(120)],.54,cord,True)
b.ops.mesh.primitive_uv_sphere_add(radius=.78,location=basket(1,0))
b.context.object.data.materials.append(cord)

# Each forewing and hindwing is a cupped, tapered surface. Veins follow
# the same curvature as the membrane and converge at the thorax.
def wing(x,y,z=0):
    a=radians(-38)
    return V((-24,21,17)) + 1.1*V((.83*x*cos(a)-y*sin(a),.83*x*sin(a)+y*cos(a),z+.12*x+.17*abs(x)))

def membrane(side, front, r, t):
    if front:
        x=.6+r*(13.6-5*t*t+1.2*t)
        y=.65+r*(4.75+8.55*t+.85*t*t)
        lift=1.9
    else:
        x=.5+r*(10.8-3.9*t*t+1.6*t)
        y=-.65+r*(-3.25+7.1*t-.65*t*t)
        lift=0
    z=.46*x+.022*x*x+lift*r+2.45*sin(pi*r)*(1-.5*t*t)-1.6*r*t*t
    return wing(side*x,y,z)

for side in [-1,1]:
    for front in [False,True]:
        rows,cols=28,48
        def surface(r,t):
            # Round the outer corners, leaving a narrower base.
            return membrane(side,front,.025+.975*r*(1-.21*t**6+.013*cos(5*pi*t)*r),t)
        vertices=[surface(i/rows,2*j/cols-1) for i in range(rows+1) for j in range(cols+1)]
        faces=[]
        for i in range(rows):
            for j in range(cols):
                k=i*(cols+1)+j
                face=(k,k+cols+1,k+cols+2,k+1)
                faces.append(face if side>0 else face[::-1])
        obj=shape('Forewing' if front else 'Hindwing',vertices,faces,amber if front else honey)
        obj.modifiers.new('Membrane','SOLIDIFY').thickness=.15
        tube('Leading edge',[surface(i/rows,1) for i in range(rows+1)],.20,edge)
        tube('Margin',[surface(1,2*j/cols-1) for j in range(cols+1)],.18,edge)
        for t in [-.74,-.38,.04,.46,.8]:
            tube('Vein',[surface(i/rows,t+.12*sin(pi*i/rows))+V((0,0,.035)) for i in range(rows+1)],.086,vein)
    tube('Antenna',[wing(side*(.5+3.2*(i/20)**2),3+i*.29,1+i*.12) for i in range(21)],.16,frame)
    b.ops.mesh.primitive_uv_sphere_add(radius=.352,location=wing(side*3.7,8.8,3.4))
    b.context.object.data.materials.append(brass)

def body(y,z,w,length,m):
    b.ops.mesh.primitive_uv_sphere_add(location=wing(0,y,z))
    obj=b.context.object
    obj.rotation_euler.z=radians(-38)
    obj.scale=(1.1*w,1.1*length,1.1*w)
    obj.data.materials.append(m)
    for f in obj.data.polygons:
        f.use_smooth=True
body(1,1.2,1.4,2.9,ink)
body(3.9,1.5,1.06,1.15,brass)
for j in range(7):
    body(-1.6-j*.95,1.2-.13*j,1.03-.095*j,.88,ink if j%2==0 else brass)
(root/'target').mkdir(exist_ok=True)
scene.render.filepath=str(root/'target'/'net-render.png')
b.ops.wm.save_as_mainfile(filepath=str(root/'target'/'Catcher.blend'))
b.ops.render.render(write_still=True)
