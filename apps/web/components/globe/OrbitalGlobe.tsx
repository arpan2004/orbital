"use client";

import { useEffect, useRef, useState } from "react";
import type { ObjectSummary, StateResponse, TrajectoryResponse } from "@/lib/api";

type CesiumModule = typeof import("cesium");
type CesiumViewer = InstanceType<CesiumModule["Viewer"]>;
type CesiumEntity = InstanceType<CesiumModule["Entity"]>;
type CesiumCartesian2 = InstanceType<CesiumModule["Cartesian2"]>;

interface OrbitalGlobeProps {
  objects: ObjectSummary[];
  states: Record<number, StateResponse>;
  selectedCatalogId: number | null;
  trajectory: TrajectoryResponse | null;
  trajectoryLoading: boolean;
  onSelectObject: (catalogId: number) => void;
}

const KM_TO_M = 1000;
const ACCENT = "#3B82F6";
const MUTED_MARKER = "#94A3B8";
const TRAJECTORY = "#60A5FA";

function toCartesian(Cesium: CesiumModule, positionKm: [number, number, number]) {
  return new Cesium.Cartesian3(
    positionKm[0] * KM_TO_M,
    positionKm[1] * KM_TO_M,
    positionKm[2] * KM_TO_M,
  );
}

export default function OrbitalGlobe({
  objects,
  states,
  selectedCatalogId,
  trajectory,
  trajectoryLoading,
  onSelectObject,
}: OrbitalGlobeProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const viewerRef = useRef<CesiumViewer | null>(null);
  const cesiumRef = useRef<CesiumModule | null>(null);
  const focusedCatalogRef = useRef<number | null>(null);
  const onSelectRef = useRef(onSelectObject);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    onSelectRef.current = onSelectObject;
  }, [onSelectObject]);

  useEffect(() => {
    let disposed = false;
    let viewer: CesiumViewer | null = null;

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
      viewer?.destroy();
      viewerRef.current = null;
      cesiumRef.current = null;
    };
  }, []);

  useEffect(() => {
    const Cesium = cesiumRef.current;
    const viewer = viewerRef.current;
    if (!ready || !Cesium || !viewer) return;

    const existing = new Map<string, CesiumEntity>();
    for (const entity of viewer.entities.values) {
      existing.set(String(entity.id), entity);
    }

    const activeIds = new Set<string>();
    for (const object of objects) {
      const state = states[object.catalog_id];
      if (!state) continue;
      const id = `object-${object.catalog_id}`;
      activeIds.add(id);
      const selected = object.catalog_id === selectedCatalogId;
      const position = toCartesian(Cesium, state.position_km);
      const point = {
        pixelSize: selected ? 10 : 6,
        color: Cesium.Color.fromCssColorString(selected ? ACCENT : MUTED_MARKER),
        outlineColor: Cesium.Color.fromCssColorString(
          selected ? "#F8FAFC" : "#0B0B10",
        ),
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

      const current = existing.get(id);
      if (current) {
        current.position = new Cesium.ConstantPositionProperty(position);
        current.point = new Cesium.PointGraphics(point);
        current.label = label ? new Cesium.LabelGraphics(label) : undefined;
      } else {
        viewer.entities.add({
          id,
          position,
          point,
          label,
        });
      }
    }

    for (const [id, entity] of existing) {
      if (id.startsWith("object-") && !activeIds.has(id)) {
        viewer.entities.remove(entity);
      }
    }

    const trajectoryId = "trajectory";
    const oldTrajectory = existing.get(trajectoryId);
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
  }, [ready, objects, states, selectedCatalogId, trajectory]);

  // Focus the camera once when a new object is selected, not on every time step.
  useEffect(() => {
    const Cesium = cesiumRef.current;
    const viewer = viewerRef.current;
    const state = selectedCatalogId === null ? undefined : states[selectedCatalogId];
    if (!ready || !Cesium || !viewer || !state || focusedCatalogRef.current === selectedCatalogId) {
      return;
    }
    focusedCatalogRef.current = selectedCatalogId;
    const position = toCartesian(Cesium, state.position_km);
    viewer.camera.flyTo({
      destination: Cesium.Cartesian3.multiplyByScalar(position, 2.6, new Cesium.Cartesian3()),
      duration: 0.8,
    });
  }, [ready, selectedCatalogId, states]);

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
          Future propagation (+90 min, SGP4)
          {trajectoryLoading && (
            <span className="h-2.5 w-2.5 animate-spin rounded-full border border-border border-t-accent" />
          )}
        </span>
        <span className="hidden sm:inline">ECEF · km</span>
      </div>
    </div>
  );
}
