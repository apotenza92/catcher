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

light((-55,60,95), 188000, 95, (1,.94,.86))
light((65,-28,65), 48000, 95, (.83,.91,1))
light((0,65,-40), 48000, 65, (1,.91,.8))

def mat(name, rgb, metal=0, rough=.38):
    m = b.data.materials.new(name)
    m.use_nodes = True
    node = m.node_tree.nodes.get('Principled BSDF')
    node.inputs['Base Color'].default_value = (*rgb,1)
    node.inputs['Metallic'].default_value = metal
    node.inputs['Roughness'].default_value = rough
    return m

silver = mat('Champagne',(.9,.67,.39),.58,.32)
brass = mat('Antique gold',(.78,.44,.17),.57,.33)
wood = mat('Petrol enamel',(.048,.16,.18),.2,.32)
silk = mat('Petrol silk',(.022,.109,.122),.08,.58)
cord = mat('Woven silk',(.34,.61,.56),.14,.44)
ink = mat('Bronze',(.105,.045,.018),.28,.43)
amber = mat('Copper silk',(.95,.215,.022),.2,.39)
honey = mat('Burnished copper',(.81,.17,.022),.16,.42)
vein = mat('Wing veins',(.53,.125,.021),.2,.43)
edge = mat('Gilded edges',(.95,.52,.13),.45,.34)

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
b.ops.mesh.primitive_uv_sphere_add(radius=3.24,location=centre-u*54.8)
b.context.object.data.materials.append(brass)

n=96
points=[basket(sin(j*pi/128),i*2*pi/n) for j in range(65) for i in range(n)]
faces=[(j*n+i,j*n+(i+1)%n,(j+1)*n+(i+1)%n,(j+1)*n+i) for i in range(n) for j in range(64)]
shape('Net lining',points,faces,silk)
for i in range(10):
    for direction in [-1,1]:
        tube('Diamond weave',[basket(sin(j*pi/200),i*pi/5+direction*j*.022) for j in range(101)],.68,cord)

# Each forewing and hindwing is a cupped, tapered surface. Veins follow
# the same curvature as the membrane and converge at the thorax.
def wing(x,y,z=0):
    a=radians(-37)
    return V((-23.4+x*cos(a)-y*sin(a),23.8+x*sin(a)+y*cos(a),13+z+.12*x))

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
    tube('Antenna',[wing(side*(.5+3.2*(i/20)**2),3+i*.29,1+i*.12) for i in range(21)],.16,silver)
    b.ops.mesh.primitive_uv_sphere_add(radius=.32,location=wing(side*3.7,8.8,3.4))
    b.context.object.data.materials.append(brass)

def body(y,z,w,length,m):
    b.ops.mesh.primitive_uv_sphere_add(location=wing(0,y,z))
    obj=b.context.object
    obj.rotation_euler.z=radians(-37)
    obj.scale=(w,length,w)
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
