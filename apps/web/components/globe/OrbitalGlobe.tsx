"use client";

import { useEffect, useRef, useState } from "react";
import type { ObjectSummary, StateResponse, TrajectoryResponse } from "@/lib/api";
import { distanceKm, lerpVec, sampleTrajectoryPosition } from "@/lib/interpolate";

type CesiumModule = typeof import("cesium");
type CesiumViewer = InstanceType<CesiumModule["Viewer"]>;
type CesiumEntity = InstanceType<CesiumModule["Entity"]>;
type CesiumCartesian2 = InstanceType<CesiumModule["Cartesian2"]>;

interface OrbitalGlobeProps {
  objects: ObjectSummary[];
  anchorStates: Record<number, StateResponse>;
  selectedCatalogId: number | null;
  trajectory: TrajectoryResponse | null;
  trajectoryLoading: boolean;
  playing: boolean;
  getSimTimeMs: () => number;
  onSelectObject: (catalogId: number) => void;
}

const KM_TO_M = 1000;
const ACCENT = "#3B82F6";
const MUTED_MARKER = "#94A3B8";
const TRAJECTORY = "#60A5FA";
const SNAP_EPSILON_KM = 350;

function toCartesian(Cesium: CesiumModule, positionKm: [number, number, number]) {
  return new Cesium.Cartesian3(
    positionKm[0] * KM_TO_M,
    positionKm[1] * KM_TO_M,
    positionKm[2] * KM_TO_M,
  );
}

export default function OrbitalGlobe({
  objects,
  anchorStates,
  selectedCatalogId,
  trajectory,
  trajectoryLoading,
  playing,
  getSimTimeMs,
  onSelectObject,
}: OrbitalGlobeProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const viewerRef = useRef<CesiumViewer | null>(null);
  const cesiumRef = useRef<CesiumModule | null>(null);
  const focusedCatalogRef = useRef<number | null>(null);
  const onSelectRef = useRef(onSelectObject);
  const entitiesRef = useRef<Map<number, CesiumEntity>>(new Map());
  const displayPositionsRef = useRef<Map<number, [number, number, number]>>(new Map());
  const trajectoryRef = useRef<TrajectoryResponse | null>(trajectory);
  const selectedIdRef = useRef<number | null>(selectedCatalogId);
  const playingRef = useRef(playing);
  const getSimTimeMsRef = useRef(getSimTimeMs);
  const anchorStatesRef = useRef(anchorStates);
  const rafRef = useRef<number | null>(null);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    onSelectRef.current = onSelectObject;
    trajectoryRef.current = trajectory;
    selectedIdRef.current = selectedCatalogId;
    playingRef.current = playing;
    getSimTimeMsRef.current = getSimTimeMs;
    anchorStatesRef.current = anchorStates;
  }, [onSelectObject, trajectory, selectedCatalogId, playing, getSimTimeMs, anchorStates]);

  useEffect(() => {
    let disposed = false;
    let viewer: CesiumViewer | null = null;
    const entities = entitiesRef.current;
    const positions = displayPositionsRef.current;

    async function init() {
      const container = containerRef.current;
      if (!container) return;
      try {
        // Cesium resolves Workers/Assets/Widgets relative to CESIUM_BASE_URL.
        (window as Window & { CESIUM_BASE_URL?: string }).CESIUM_BASE_URL = "/cesium/";
        const Cesium = await import("cesium");
        if (disposed || !containerRef.current) return;
        cesiumRef.current = Cesium;

        const baseLayer = Cesium.ImageryLayer.fromProviderAsync(
          Cesium.TileMapServiceImageryProvider.fromUrl(
            "/cesium/Assets/Textures/NaturalEarthII",
          ),
        );
        viewer = new Cesium.Viewer(container, {
          baseLayer,
          geocoder: false,
          homeButton: false,
          sceneModePicker: false,
          baseLayerPicker: false,
          navigationHelpButton: false,
          animation: false,
          timeline: false,
          fullscreenButton: false,
          infoBox: false,
          selectionIndicator: false,
          requestRenderMode: true,
          maximumRenderTimeChange: Infinity,
          scene3DOnly: true,
        });
        viewerRef.current = viewer;

        const scene = viewer.scene;
        scene.backgroundColor = Cesium.Color.fromCssColorString("#0B0B10");
        scene.globe.baseColor = Cesium.Color.fromCssColorString("#0B0B10");
        scene.globe.enableLighting = false;
        scene.globe.showGroundAtmosphere = false;
        if (scene.skyBox) scene.skyBox.show = false;
        if (scene.skyAtmosphere) scene.skyAtmosphere.show = false;
        if (scene.sun) scene.sun.show = false;
        if (scene.moon) scene.moon.show = false;
        scene.camera.setView({
          destination: Cesium.Cartesian3.fromDegrees(0, 20, 26_000_000),
        });

        viewer.screenSpaceEventHandler.setInputAction(
          (click: { position: CesiumCartesian2 }) => {
            const picked = scene.pick(click.position);
            if (Cesium.defined(picked) && typeof picked?.id === "string") {
              const match = /^object-(\d+)$/.exec(picked.id);
              if (match) onSelectRef.current(Number(match[1]));
            }
          },
          Cesium.ScreenSpaceEventType.LEFT_CLICK,
        );
        setReady(true);
      } catch (cause) {
        if (!disposed) {
          setError(cause instanceof Error ? cause.message : "Failed to initialize CesiumJS");
        }
      }
    }

    void init();
    return () => {
      disposed = true;
      setReady(false);
      if (rafRef.current !== null) cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
      entities.clear();
      positions.clear();
      viewer?.destroy();
      viewerRef.current = null;
      cesiumRef.current = null;
    };
  }, []);

  // Create/update entities and static trajectory. Positions for the selected object
  // are driven by the animation loop below (no React state updates per frame).
  useEffect(() => {
    const Cesium = cesiumRef.current;
    const viewer = viewerRef.current;
    if (!ready || !Cesium || !viewer) return;

    const active = new Set<number>();
    for (const object of objects) {
      const state = anchorStates[object.catalog_id];
      if (!state) continue;
      active.add(object.catalog_id);
      const selected = object.catalog_id === selectedCatalogId;
      const target = state.position_km;
      const prev = displayPositionsRef.current.get(object.catalog_id);
      // Snap if first render or selection/time jump is large; otherwise keep current.
      const positionKm =
        !prev || distanceKm(prev, target) > SNAP_EPSILON_KM ? target : prev;
      displayPositionsRef.current.set(object.catalog_id, positionKm);
      const point = {
        pixelSize: selected ? 10 : 6,
        color: Cesium.Color.fromCssColorString(selected ? ACCENT : MUTED_MARKER),
        outlineColor: Cesium.Color.fromCssColorString(selected ? "#F8FAFC" : "#0B0B10"),
        outlineWidth: selected ? 2 : 1,
        disableDepthTestDistance: Number.POSITIVE_INFINITY,
      };
      const label = selected
        ? {
            text: object.name,
            font: "12px 'Fira Code', monospace",
            fillColor: Cesium.Color.fromCssColorString("#F8FAFC"),
            outlineColor: Cesium.Color.fromCssColorString("#0B0B10"),
            outlineWidth: 3,
            style: Cesium.LabelStyle.FILL_AND_OUTLINE,
            pixelOffset: new Cesium.Cartesian2(12, -8),
            horizontalOrigin: Cesium.HorizontalOrigin.LEFT,
            verticalOrigin: Cesium.VerticalOrigin.BOTTOM,
            disableDepthTestDistance: Number.POSITIVE_INFINITY,
          }
        : undefined;

      const existing = entitiesRef.current.get(object.catalog_id);
      if (existing) {
        existing.position = new Cesium.ConstantPositionProperty(toCartesian(Cesium, positionKm));
        existing.point = new Cesium.PointGraphics(point);
        existing.label = label ? new Cesium.LabelGraphics(label) : undefined;
      } else {
        const entity = viewer.entities.add({
          id: `object-${object.catalog_id}`,
          position: toCartesian(Cesium, positionKm),
          point,
          label,
        });
        entitiesRef.current.set(object.catalog_id, entity);
      }
    }

    for (const [catalogId, entity] of entitiesRef.current) {
      if (!active.has(catalogId)) {
        viewer.entities.remove(entity);
        entitiesRef.current.delete(catalogId);
        displayPositionsRef.current.delete(catalogId);
      }
    }

    const trajectoryId = "trajectory";
    const oldTrajectory = viewer.entities.getById(trajectoryId);
    if (oldTrajectory) viewer.entities.remove(oldTrajectory);
    if (trajectory && trajectory.samples.length > 1) {
      viewer.entities.add({
        id: trajectoryId,
        polyline: {
          positions: trajectory.samples.map((sample) =>
            toCartesian(Cesium, sample.position_km),
          ),
          width: 2,
          material: new Cesium.PolylineDashMaterialProperty({
            color: Cesium.Color.fromCssColorString(TRAJECTORY).withAlpha(0.85),
            dashLength: 10,
          }),
          arcType: Cesium.ArcType.NONE,
        },
      });
    }
    viewer.scene.requestRender();
  }, [ready, objects, anchorStates, selectedCatalogId, trajectory]);

  // Smooth motion: interpolate selected object's position from trajectory samples.
  useEffect(() => {
    const Cesium = cesiumRef.current;
    const viewer = viewerRef.current;
    if (!ready || !Cesium || !viewer) return;

    let cancelled = false;
    const animate = () => {
      if (cancelled) return;
      const catalogId = selectedIdRef.current;
      const samples = trajectoryRef.current?.samples ?? [];
      if (catalogId !== null && samples.length > 1) {
        const target = sampleTrajectoryPosition(samples, getSimTimeMsRef.current());
        const entity = entitiesRef.current.get(catalogId);
        if (target && entity) {
          const prev = displayPositionsRef.current.get(catalogId);
          // Snap on large jumps (selection/time scrub), ease slightly during playback.
          const next =
            !prev || distanceKm(prev, target) > SNAP_EPSILON_KM
              ? target
              : lerpVec(prev, target, playingRef.current ? 0.35 : 1);
          displayPositionsRef.current.set(catalogId, next);
          entity.position = new Cesium.ConstantPositionProperty(toCartesian(Cesium, next));
          viewer.scene.requestRender();
        }
      }
      rafRef.current = requestAnimationFrame(animate);
    };

    rafRef.current = requestAnimationFrame(animate);
    return () => {
      cancelled = true;
      if (rafRef.current !== null) cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    };
  }, [ready]);

  // Focus the camera once when a new object is selected.
  useEffect(() => {
    const Cesium = cesiumRef.current;
    const viewer = viewerRef.current;
    const state = selectedCatalogId === null ? undefined : anchorStates[selectedCatalogId];
    if (!ready || !Cesium || !viewer || !state || focusedCatalogRef.current === selectedCatalogId) {
      return;
    }
    focusedCatalogRef.current = selectedCatalogId;
    const position = toCartesian(Cesium, state.position_km);
    viewer.camera.flyTo({
      destination: Cesium.Cartesian3.multiplyByScalar(position, 2.6, new Cesium.Cartesian3()),
      duration: 0.8,
    });
  }, [ready, selectedCatalogId, anchorStates]);

  return (
    <div className="relative h-full w-full overflow-hidden bg-background">
      <div ref={containerRef} className="h-full w-full" aria-label="3D orbital globe" />
      {!ready && !error && (
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center bg-background">
          <div className="flex flex-col items-center gap-3 text-secondary">
            <div className="h-8 w-8 animate-spin rounded-full border-2 border-border border-t-accent" />
            <p className="font-mono text-xs uppercase tracking-widest">Initializing globe</p>
          </div>
        </div>
      )}
      {error && (
        <div
          role="alert"
          className="absolute inset-0 flex items-center justify-center bg-background p-6"
        >
          <p className="max-w-md font-mono text-sm text-destructive">
            Globe unavailable: {error}
          </p>
        </div>
      )}
      <div className="pointer-events-none absolute bottom-3 left-3 flex flex-wrap items-center gap-x-4 gap-y-1 rounded-sm border border-border bg-surface/90 px-3 py-2 font-mono text-[11px] text-secondary">
        <span className="flex items-center gap-2">
          <span className="inline-block h-2 w-2 rounded-full bg-accent ring-1 ring-foreground" />
          Catalog-derived state (SGP4)
        </span>
        <span className="flex items-center gap-2">
          <span className="inline-block h-0.5 w-4 border-t-2 border-dashed border-[#60A5FA]" />
          Future propagation (SGP4 trajectory)
          {trajectoryLoading && (
            <span className="h-2.5 w-2.5 animate-spin rounded-full border border-border border-t-accent" />
          )}
        </span>
        <span className="hidden sm:inline">ECEF · km</span>
      </div>
    </div>
  );
}
