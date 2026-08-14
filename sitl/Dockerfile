# Optional local build of ArduPilot SITL (pinned tag).
# Prefer `docker compose up sitl` (prebuilt) for fast iteration.
# Use this only when you want a reproducible in-repo recipe:
#   docker compose --profile build build sitl-local
#   docker compose --profile build up sitl-local

FROM ubuntu:22.04

ARG COPTER_TAG=Copter-4.5.7
ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update && apt-get install -y --no-install-recommends \
    git sudo lsb-release tzdata python3 python3-pip python3-dev \
    build-essential ccache gawk genromfs libxml2-dev libxslt-dev \
    python3-numpy python3-pyparsing python3-serial python3-matplotlib \
    && rm -rf /var/lib/apt/lists/*

# Avoid git:// which is often blocked
RUN git config --global url."https://github.com/".insteadOf git://github.com/

WORKDIR /
RUN git clone --depth 1 --branch "${COPTER_TAG}" https://github.com/ArduPilot/ardupilot.git ardupilot
WORKDIR /ardupilot
RUN git submodule update --init --recursive --depth 1

# ArduPilot install scripts expect a non-root-friendly env; run as root in container.
RUN Tools/environment_install/install-prereqs-ubuntu.sh -y || true
RUN pip3 install --no-cache-dir MAVProxy pymavlink empy==3.3.4 pexpect future

RUN ./waf distclean \
 && ./waf configure --board sitl \
 && ./waf copter

EXPOSE 5760/tcp
EXPOSE 14550/udp

ENV INSTANCE=0 \
    LAT=42.3898 \
    LON=-71.1476 \
    ALT=14 \
    DIR=270 \
    MODEL=+ \
    SPEEDUP=1 \
    VEHICLE=ArduCopter \
    PATH="/ardupilot/Tools/autotest:/usr/local/bin:${PATH}"

# Repo extras (compose bind-mounts sitl/extra.parm over this for live edits).
COPY extra.parm /gcs/extra.parm

# --no-mavproxy: expose native SITL TCP on 5760 for gcs_cli (tcpout:127.0.0.1:5760)
# --add-param-file: applied after `-w` wipe + stock copter.parm
ENTRYPOINT ["bash", "-lc", "exec /ardupilot/Tools/autotest/sim_vehicle.py --vehicle ${VEHICLE} -I${INSTANCE} --custom-location=${LAT},${LON},${ALT},${DIR} -w --frame ${MODEL} --no-rebuild --speedup ${SPEEDUP} --no-mavproxy --add-param-file /gcs/extra.parm"]
