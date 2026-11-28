# Orien miner: `orien mine` for any Linux server, on x86 or ARM.
#
#   docker run -d --restart unless-stopped --name orien oriennetwork/miner YOUR_ORN_ADDRESS
#
# Add --cpu 50 (a percentage) or --threads 4 after the address to use less
# of the processor. orien keeps itself on the newest release signed with the
# Orien release key, so the image only needs rebuilding for its own changes.
FROM debian:bookworm-slim
ARG TARGETARCH
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --home-dir /data orien \
    && mkdir /opt/orien && chown orien /opt/orien
COPY --chown=orien builds/${TARGETARCH}/orien /opt/orien/orien
COPY --chown=orien genesis.json /opt/orien/genesis.json
COPY entrypoint.sh /usr/local/bin/orien-miner
ENV ORIEN_HOME=/data ORIEN_GENESIS=/opt/orien/genesis.json
VOLUME /data
USER orien
WORKDIR /data
ENTRYPOINT ["/usr/local/bin/orien-miner"]
