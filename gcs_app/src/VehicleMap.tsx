import { useEffect, useMemo } from "react";
import { MapContainer, Marker, TileLayer, useMap } from "react-leaflet";
import L from "leaflet";
import "leaflet/dist/leaflet.css";

/** ArduPilot SITL default home (CMAC). */
export const DEFAULT_MAP_CENTER: [number, number] = [-35.363261, 149.16523];

type Props = {
  lat: number | null;
  lon: number | null;
  yawDeg: number | null;
  follow: boolean;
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

export function VehicleMap({ lat, lon, yawDeg, follow }: Props) {
  const hasFix = lat != null && lon != null;
  const center: [number, number] = hasFix ? [lat, lon] : DEFAULT_MAP_CENTER;
  const icon = useMemo(() => vehicleIcon(yawDeg), [yawDeg]);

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
        {hasFix ? <Marker position={[lat, lon]} icon={icon} /> : null}
      </MapContainer>
      {!hasFix ? <p className="map-overlay">Waiting for position…</p> : null}
    </div>
  );
}
