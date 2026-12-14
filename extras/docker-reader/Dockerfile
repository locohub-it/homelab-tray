FROM python:3.13-alpine
LABEL org.opencontainers.image.title="homelab-tray-docker-reader" \
      org.opencontainers.image.description="Read-only Docker reader for HomeLab Tray" \
      org.opencontainers.image.source="https://github.com/locohub-it/homelab-tray" \
      org.opencontainers.image.version="1.0.0"
COPY reader.py /app/reader.py
WORKDIR /app
EXPOSE 9403
CMD ["python", "-u", "reader.py"]
