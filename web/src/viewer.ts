import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { Line2 } from 'three/examples/jsm/lines/Line2.js';
import { LineGeometry } from 'three/examples/jsm/lines/LineGeometry.js';
import { LineMaterial } from 'three/examples/jsm/lines/LineMaterial.js';
import { regions } from './slicer';

function cssColor(name: string): THREE.Color {
  return new THREE.Color(getComputedStyle(document.documentElement).getPropertyValue(name).trim());
}

/** Z-up orbit viewer with a build plate and the slicer cut. Renders only when something changes. */
export class Viewer {
  private renderer: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private camera = new THREE.PerspectiveCamera(32, 1, 0.1, 5000);
  private controls: OrbitControls;
  private part: THREE.Group | null = null;
  private slice = new THREE.Group();
  private grid: THREE.GridHelper | null = null;
  private below = new THREE.Plane(new THREE.Vector3(0, 0, -1), 0);
  private above = new THREE.Plane(new THREE.Vector3(0, 0, 1), 0);
  private lineMaterials: LineMaterial[] = [];
  private frame = 0;
  private center = new THREE.Vector3();
  private radius = 50;
  private fitted = false;

  constructor(private host: HTMLElement) {
    this.renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.renderer.localClippingEnabled = true;
    host.appendChild(this.renderer.domElement);
    this.renderer.domElement.setAttribute('role', 'img');
    this.renderer.domElement.setAttribute('aria-label', '3D view of the part. Drag to orbit, scroll to zoom.');
    this.renderer.domElement.tabIndex = 0;

    this.camera.up.set(0, 0, 1);
    this.scene.add(this.slice);
    this.scene.add(new THREE.HemisphereLight(0xffffff, 0x20242a, 1.3));
    const key = new THREE.DirectionalLight(0xffffff, 2.2);
    key.position.set(-60, -80, 120);
    this.scene.add(key);
    const fill = new THREE.DirectionalLight(0xffffff, 0.6);
    fill.position.set(90, 40, 30);
    this.scene.add(fill);

    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.enableDamping = !window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    this.controls.addEventListener('change', () => this.requestRender());

    new ResizeObserver(() => this.resize()).observe(host);
    document.addEventListener('visibilitychange', () => {
      if (!document.hidden) this.requestRender();
    });
    this.resize();
  }

  private resize(): void {
    const { clientWidth: w, clientHeight: h } = this.host;
    if (w === 0 || h === 0) return;
    this.renderer.setSize(w, h, false);
    this.renderer.domElement.style.width = `${w}px`;
    this.renderer.domElement.style.height = `${h}px`;
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    for (const m of this.lineMaterials) m.resolution.set(w, h);
    this.requestRender();
  }

  requestRender(): void {
    if (this.frame || document.hidden) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      this.controls.update();
      this.renderer.render(this.scene, this.camera);
    });
  }

  /** Replace the displayed part. The camera is only refitted for the first part or when asked. */
  setMesh(positions: Float32Array, indices: Uint32Array, min: number[], max: number[], refit: boolean): void {
    if (this.part) {
      this.scene.remove(this.part);
      this.part.traverse((o) => {
        if (o instanceof THREE.Mesh) o.geometry.dispose();
      });
    }
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
    geometry.setIndex(new THREE.BufferAttribute(indices, 1));
    geometry.computeBoundingSphere();

    const solid = new THREE.Mesh(
      geometry,
      new THREE.MeshStandardMaterial({
        color: cssColor('--part'),
        roughness: 0.62,
        metalness: 0.05,
        flatShading: true,
        side: THREE.DoubleSide,
        clippingPlanes: [this.below],
      }),
    );
    const ghost = new THREE.Mesh(
      geometry,
      new THREE.MeshBasicMaterial({
        color: cssColor('--ghost'),
        transparent: true,
        opacity: 0.1,
        depthWrite: false,
        clippingPlanes: [this.above],
      }),
    );
    ghost.renderOrder = 1;
    this.part = new THREE.Group();
    this.part.add(solid, ghost);
    this.scene.add(this.part);

    const lo = new THREE.Vector3(...(min as [number, number, number]));
    const hi = new THREE.Vector3(...(max as [number, number, number]));
    this.center.addVectors(lo, hi).multiplyScalar(0.5);
    this.radius = Math.max(lo.distanceTo(hi) / 2, 1);
    this.buildPlate(lo, hi);
    this.setCut(hi.z, hi.z);
    if (refit || !this.fitted) this.fit();
    this.requestRender();
  }

  /** Remove the part and the cut outline. */
  clear(): void {
    if (this.part) {
      this.scene.remove(this.part);
      this.part.traverse((o) => {
        if (o instanceof THREE.Mesh) o.geometry.dispose();
      });
      this.part = null;
    }
    this.setSlice(null, []);
  }

  private buildPlate(lo: THREE.Vector3, hi: THREE.Vector3): void {
    if (this.grid) {
      this.scene.remove(this.grid);
      this.grid.geometry.dispose();
    }
    const span = Math.max(hi.x - lo.x, hi.y - lo.y, 20);
    const size = Math.ceil((span * 1.8) / 10) * 10;
    this.grid = new THREE.GridHelper(size, size / 10, cssColor('--grid-major'), cssColor('--grid'));
    this.grid.rotation.x = Math.PI / 2;
    this.grid.position.set(this.center.x, this.center.y, 0);
    this.scene.add(this.grid);
  }

  fit(): void {
    const dir = new THREE.Vector3(1, -1.15, 0.8).normalize();
    const vHalf = THREE.MathUtils.degToRad(this.camera.fov / 2);
    const hHalf = Math.atan(Math.tan(vHalf) * this.camera.aspect);
    const dist = (this.radius / Math.sin(Math.min(vHalf, hHalf))) * 1.08;
    this.camera.position.copy(this.center).addScaledVector(dir, dist);
    this.camera.near = Math.max(dist / 200, 0.05);
    this.camera.far = dist * 20;
    this.camera.updateProjectionMatrix();
    this.controls.target.copy(this.center);
    this.controls.update();
    this.fitted = true;
    this.requestRender();
  }

  /** Show the part up to height `z`; above it only a faint ghost remains. */
  setCut(z: number, height: number): void {
    const full = z >= height - 1e-6;
    this.below.constant = full ? 1e6 : z;
    this.above.constant = full ? 1e6 : -z;
    if (this.part) this.part.children[1]!.visible = !full;
    this.requestRender();
  }

  /** Outline and fill of the cut face; pass null to clear. */
  setSlice(z: number | null, loops: Float32Array[]): void {
    for (const child of [...this.slice.children]) {
      this.slice.remove(child);
      if (child instanceof Line2 || child instanceof THREE.Mesh) child.geometry.dispose();
    }
    this.lineMaterials = [];
    if (z === null || loops.length === 0) {
      this.requestRender();
      return;
    }
    const accent = cssColor('--accent');
    const { clientWidth: w, clientHeight: h } = this.host;
    const make = (width: number, opacity: number, order: number) => {
      const m = new LineMaterial({ color: accent.getHex(), linewidth: width, transparent: true, opacity, depthTest: false });
      m.resolution.set(w, h);
      this.lineMaterials.push(m);
      return { m, order };
    };
    const glow = make(9, 0.18, 3);
    const core = make(2.2, 1, 4);
    for (const loop of loops) {
      const pts: number[] = [];
      for (let i = 0; i < loop.length; i += 2) pts.push(loop[i]!, loop[i + 1]!, z + 0.01);
      pts.push(loop[0]!, loop[1]!, z + 0.01);
      for (const { m, order } of [glow, core]) {
        const g = new LineGeometry();
        g.setPositions(pts);
        const line = new Line2(g, m);
        line.renderOrder = order;
        this.slice.add(line);
      }
    }
    for (const r of regions(loops)) {
      const shape = new THREE.Shape();
      const path = (loop: Float32Array, target: THREE.Path) => {
        target.moveTo(loop[0]!, loop[1]!);
        for (let i = 2; i < loop.length; i += 2) target.lineTo(loop[i]!, loop[i + 1]!);
        target.closePath();
      };
      path(r.outer, shape);
      for (const hole of r.holes) {
        const p = new THREE.Path();
        path(hole, p);
        shape.holes.push(p);
      }
      const cap = new THREE.Mesh(
        new THREE.ShapeGeometry(shape),
        new THREE.MeshBasicMaterial({ color: accent, transparent: true, opacity: 0.1, depthWrite: false, side: THREE.DoubleSide }),
      );
      cap.position.z = z;
      cap.renderOrder = 2;
      this.slice.add(cap);
    }
    this.requestRender();
  }
}
