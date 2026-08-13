import { useEffect, useMemo } from "react";
import { MapContainer, Marker, Polyline, TileLayer, useMap, useMapEvents } from "react-leaflet";
import L from "leaflet";
import type { MissionItem } from "./bridge";
import "leaflet/dist/leaflet.css";

/** ArduPilot SITL default home (CMAC). */
export const DEFAULT_MAP_CENTER: [number, number] = [-35.363261, 149.16523];

type Props = {
  lat: number | null;
  lon: number | null;
  yawDeg: number | null;
  follow: boolean;
  trail: [number, number][];
  homeLat: number | null;
  homeLon: number | null;
  missionItems: MissionItem[];
  clickToAdd: boolean;
  onMapClick?: (lat: number, lon: number) => void;
  onWaypointMove?: (seq: number, lat: number, lon: number) => void;
};

function FollowCamera({
  lat,
  lon,
  follow,
}: {
  lat: number | null;
  lon: number | null;
  follow: boolean;
}) {
  const map = useMap();
  useEffect(() => {
    if (!follow || lat == null || lon == null) return;
    map.panTo([lat, lon], { animate: true, duration: 0.35 });
  }, [follow, lat, lon, map]);
  return null;
}

function ClickCapture({
  enabled,
  onClick,
}: {
  enabled: boolean;
  onClick?: (lat: number, lon: number) => void;
}) {
  useMapEvents({
    click(e) {
      if (!enabled || !onClick) return;
      onClick(e.latlng.lat, e.latlng.lng);
    },
  });
  return null;
}

function vehicleIcon(yawDeg: number | null): L.DivIcon {
  const yaw = yawDeg ?? 0;
  return L.divIcon({
    className: "vehicle-marker",
    iconSize: [28, 28],
    iconAnchor: [14, 14],
    html: `<div class="vehicle-marker-rot" style="transform:rotate(${yaw}deg)">
      <svg viewBox="0 0 28 28" width="28" height="28" aria-hidden="true">
        <path d="M14 2 L22 24 L14 19 L6 24 Z" fill="#1c1917" stroke="#fafaf9" stroke-width="1.5"/>
      </svg>
    </div>`,
  });
}

function homeIcon(): L.DivIcon {
  return L.divIcon({
    className: "home-marker",
    iconSize: [22, 22],
    iconAnchor: [11, 11],
    html: `<div class="home-marker-inner" title="Home">H</div>`,
  });
}

function wpIcon(seq: number): L.DivIcon {
  return L.divIcon({
    className: "wp-marker",
    iconSize: [22, 22],
    iconAnchor: [11, 11],
    html: `<div class="wp-marker-inner">${seq}</div>`,
  });
}

export function VehicleMap({
  lat,
  lon,
  yawDeg,
  follow,
  trail,
  homeLat,
  homeLon,
  missionItems,
  clickToAdd,
  onMapClick,
  onWaypointMove,
}: Props) {
  const hasFix = lat != null && lon != null;
  const center: [number, number] = hasFix ? [lat, lon] : DEFAULT_MAP_CENTER;
  const icon = useMemo(() => vehicleIcon(yawDeg), [yawDeg]);
  const home = useMemo(() => homeIcon(), []);
  const missionLine = missionItems.map((i) => [i.latDeg, i.lonDeg] as [number, number]);

  return (
    <div className="map-shell">
      <MapContainer
        center={center}
        zoom={17}
        className="map-canvas"
        zoomControl={true}
        attributionControl={true}
      >
        <TileLayer
          attribution='&copy; <a href="https://www.openstreetmap.org/copyright">OSM</a>'
          url="https://{s}.tile.openstreetmap.org/{z}/{x}/{y}.png"
        />
        <FollowCamera lat={lat} lon={lon} follow={follow} />
        <ClickCapture enabled={clickToAdd} onClick={onMapClick} />
        {trail.length >= 2 ? (
          <Polyline positions={trail} pathOptions={{ color: "#44403c", weight: 2, opacity: 0.55 }} />
        ) : null}
        {missionLine.length >= 2 ? (
          <Polyline
            positions={missionLine}
            pathOptions={{ color: "#b45309", weight: 3, opacity: 0.85, dashArray: "6 6" }}
          />
        ) : null}
        {homeLat != null && homeLon != null ? (
          <Marker position={[homeLat, homeLon]} icon={home} />
        ) : null}
        {missionItems.map((item) =>
          item.isHome ? null : (
            <Marker
              key={`wp-${item.seq}`}
              position={[item.latDeg, item.lonDeg]}
              icon={wpIcon(item.seq)}
              draggable={true}
              eventHandlers={{
                dragend: (e) => {
                  const p = (e.target as L.Marker).getLatLng();
                  onWaypointMove?.(item.seq, p.lat, p.lng);
                },
              }}
            />
          ),
        )}
        {hasFix ? <Marker position={[lat, lon]} icon={icon} zIndexOffset={500} /> : null}
      </MapContainer>
      {!hasFix ? <p className="map-overlay">Waiting for position…</p> : null}
      {clickToAdd ? <p className="map-overlay add-mode">Click map to add waypoint</p> : null}
    </div>
  );
}
