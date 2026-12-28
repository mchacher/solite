/*
 * Drives the vendored mdns.c (vendor/mdns, spec 125) on the computer and prints every packet it
 * sends, one "PKT <hex>" line each. Run by ../mdns_nsec.rs, which decodes and judges them.
 *
 *   harness <box> query <name> <type> <source port>
 *   harness <box> browse | probe | announce | bye | twice | full
 *
 * <box>: no6 (IPv4 alone), ip6 (IPv6 addresses too), ip6-quiet (the box has an IPv6 address the
 * component does not serve), no4 (no IPv4 address), dup-ip6 (IPv6 on the other interface of the
 * same subnet), dup4 (Wi-Fi and Ethernet both up on one subnet, IPv4 alone), dup4-ip6 (the same,
 * with an IPv6 address on the other link).
 */
#include "mdns.c"

#define BOX "solite-abc123"
#define ALIAS "solite"

static const char *box = "no6";

static bool box_is(const char *mode)
{
    return strcmp(box, mode) == 0;
}

/* ---- What mdns.c asks of ESP-IDF, as far as the paths above reach. ---- */

struct esp_netif_obj {
    int number;
};
static struct esp_netif_obj netifs[MDNS_MAX_INTERFACES] = {{0}, {1}, {2}};

esp_netif_t *esp_netif_get_handle_from_ifkey(const char *key)
{
    if (strcmp(key, "WIFI_STA_DEF") == 0) {
        return &netifs[0];
    }
    if (strcmp(key, "ETH_DEF") == 0) {
        return &netifs[2];
    }
    return &netifs[1];
}

esp_err_t esp_netif_get_ip_info(esp_netif_t *netif, esp_netif_ip_info_t *info)
{
    memset(info, 0, sizeof(*info));
    if (!netif) {
        return ESP_FAIL;
    }
    if (!box_is("no4")) {
        const uint8_t octets[4] = {192, 0, 2, 10};
        memcpy(&info->ip.addr, octets, 4);
    }
    return ESP_OK;
}

static const uint8_t LINK_LOCAL[16] = {0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};

static bool netif_has_ip6(const esp_netif_t *netif)
{
    return netif && (box_is("ip6") || box_is("ip6-quiet")
                     || ((box_is("dup-ip6") || box_is("dup4-ip6")) && netif->number != 0));
}

int esp_netif_get_all_ip6(esp_netif_t *netif, esp_ip6_addr_t ip6s[])
{
    if (!netif_has_ip6(netif)) {
        return 0;
    }
    memcpy(ip6s[0].addr, LINK_LOCAL, 16);
    return 1;
}

esp_err_t esp_netif_get_ip6_linklocal(esp_netif_t *netif, esp_ip6_addr_t *ip6)
{
    if (!netif_has_ip6(netif)) {
        return ESP_FAIL;
    }
    memcpy(ip6->addr, LINK_LOCAL, 16);
    return ESP_OK;
}

bool mdns_is_netif_ready(mdns_if_t tcpip_if, mdns_ip_protocol_t ip_protocol)
{
    (void)tcpip_if;
    return ip_protocol == MDNS_IP_PROTOCOL_V4 || box_is("ip6");
}

size_t _mdns_udp_pcb_write(mdns_if_t tcpip_if, mdns_ip_protocol_t ip_protocol, const esp_ip_addr_t *ip,
                           uint16_t port, uint8_t *data, size_t len)
{
    (void)tcpip_if;
    (void)ip_protocol;
    (void)ip;
    (void)port;
    printf("PKT ");
    for (size_t i = 0; i < len; i++) {
        printf("%02x", data[i]);
    }
    printf("\n");
    return len;
}

esp_err_t _mdns_pcb_init(mdns_if_t tcpip_if, mdns_ip_protocol_t ip_protocol)
{
    (void)tcpip_if;
    (void)ip_protocol;
    return ESP_OK;
}

esp_err_t _mdns_pcb_deinit(mdns_if_t tcpip_if, mdns_ip_protocol_t ip_protocol)
{
    return _mdns_pcb_init(tcpip_if, ip_protocol);
}

void *_mdns_get_packet_data(mdns_rx_packet_t *packet)
{
    return packet->pb->payload;
}

size_t _mdns_get_packet_len(mdns_rx_packet_t *packet)
{
    return packet->pb->len;
}

void _mdns_packet_free(mdns_rx_packet_t *packet)
{
    (void)packet;
}

void *mdns_mem_malloc(size_t size)
{
    return malloc(size);
}

void *mdns_mem_calloc(size_t num, size_t size)
{
    return calloc(num, size);
}

void mdns_mem_free(void *ptr)
{
    free(ptr);
}

char *mdns_mem_strdup(const char *s)
{
    return strdup(s);
}

char *mdns_mem_strndup(const char *s, size_t n)
{
    return strndup(s, n);
}

uint32_t xTaskGetTickCount(void)
{
    return 0;
}

uint32_t esp_random(void)
{
    return 0;
}

/* ---- The box: its name, the alias, the service it announces. ---- */

static mdns_ip_addr_t *address(uint8_t type, mdns_ip_addr_t *next)
{
    mdns_ip_addr_t *item = calloc(1, sizeof(*item));
    item->addr.type = type;
    if (type == ESP_IPADDR_TYPE_V4) {
        const uint8_t octets[4] = {192, 0, 2, 10};
        memcpy(&item->addr.u_addr.ip4.addr, octets, 4);
    } else {
        memcpy(item->addr.u_addr.ip6.addr, LINK_LOCAL, 16);
    }
    item->next = next;
    return item;
}

static mdns_srv_item_t service_item;
static mdns_service_t service = {
    .instance = BOX, .service = "_solite", .proto = "_tcp", .port = 80,
};

static void start(void)
{
    _mdns_server = calloc(1, sizeof(*_mdns_server));
    _mdns_server->hostname = BOX;
    _mdns_server->instance = BOX;
    _mdns_self_host.hostname = BOX;
    _mdns_server->interfaces[0].pcbs[MDNS_IP_PROTOCOL_V4].state = PCB_RUNNING;
    if (box_is("dup-ip6")) {
        s_esp_netifs[0].duplicate = 1;
        _mdns_server->interfaces[0].pcbs[MDNS_IP_PROTOCOL_V6].state = PCB_DUP;
    }
    if (box_is("dup4") || box_is("dup4-ip6")) {
        s_esp_netifs[0].duplicate = 1;
        _mdns_server->interfaces[1].pcbs[MDNS_IP_PROTOCOL_V4].state = PCB_DUP;
    }
    mdns_ip_addr_t *list = box_is("no4") ? address(ESP_IPADDR_TYPE_V6, NULL) : address(ESP_IPADDR_TYPE_V4, NULL);
    if (box_is("ip6") || box_is("ip6-quiet")) {
        list = address(ESP_IPADDR_TYPE_V6, list);
    }
    _mdns_delegate_hostname_add(ALIAS, list);
    service.hostname = BOX;
    service_item.service = &service;
    _mdns_server->services = &service_item;
}

/* The answers to a shared question wait in the queue; here they leave at once. */
static void flush_queue(void)
{
    while (_mdns_server->tx_queue_head) {
        mdns_tx_packet_t *packet = _mdns_server->tx_queue_head;
        _mdns_server->tx_queue_head = packet->next;
        _mdns_dispatch_tx_packet(packet);
        _mdns_free_tx_packet(packet);
    }
}

static size_t put_label(uint8_t *out, const char *label)
{
    size_t len = strlen(label);
    out[0] = (uint8_t)len;
    memcpy(out + 1, label, len);
    return len + 1;
}

/* One question for <labels>.local, received from another computer. */
static void receive(const char *first, const char *second, uint16_t type, uint16_t port)
{
    static uint8_t data[256];
    size_t at = MDNS_HEAD_LEN;
    data[5] = 1; /* one question */
    at += put_label(data + at, first);
    if (second) {
        at += put_label(data + at, second);
    }
    at += put_label(data + at, "local");
    data[at++] = 0;
    data[at++] = (uint8_t)(type >> 8);
    data[at++] = (uint8_t)type;
    data[at++] = 0;
    data[at++] = 1; /* class IN */

    struct pbuf buffer = {.payload = data, .len = (uint16_t)at, .tot_len = (uint16_t)at};
    mdns_rx_packet_t packet = {.tcpip_if = 0, .ip_protocol = MDNS_IP_PROTOCOL_V4, .pb = &buffer,
                               .src_port = port, .multicast = 1};
    packet.src.type = ESP_IPADDR_TYPE_V4;
    const uint8_t from[4] = {192, 0, 2, 99};
    memcpy(&packet.src.u_addr.ip4.addr, from, 4);
    mdns_parse_packet(&packet);
    flush_queue();
}

/* More hosts than a packet holds: what does not fit is left out whole. */
static void full(void)
{
    static char names[30][32];
    mdns_tx_packet_t *packet = _mdns_alloc_packet_default(0, MDNS_IP_PROTOCOL_V4);
    for (int i = 0; i < 30; i++) {
        snprintf(names[i], sizeof(names[i]), "annex-host-number-%02d", i);
        _mdns_delegate_hostname_add(names[i], address(ESP_IPADDR_TYPE_V4, NULL));
        mdns_host_item_t *host = mdns_get_host_item(names[i]);
        _mdns_alloc_answer(&packet->answers, MDNS_TYPE_A, NULL, host, true, false);
        _mdns_alloc_answer(&packet->additional, MDNS_TYPE_AAAA, NULL, host, true, false);
    }
    _mdns_dispatch_tx_packet(packet);
    _mdns_free_tx_packet(packet);
}

/* One host asked for twice in a packet, by its name and through the service. */
static void twice(void)
{
    mdns_tx_packet_t *packet = _mdns_alloc_packet_default(0, MDNS_IP_PROTOCOL_V4);
    _mdns_alloc_answer(&packet->answers, MDNS_TYPE_A, NULL, &_mdns_self_host, true, false);
    _mdns_alloc_answer(&packet->answers, MDNS_TYPE_AAAA, NULL, &_mdns_self_host, true, false);
    _mdns_alloc_answer(&packet->answers, MDNS_TYPE_AAAA, &service, &_mdns_self_host, true, false);
    _mdns_alloc_answer(&packet->additional, MDNS_TYPE_AAAA, &service, &_mdns_self_host, true, false);
    _mdns_dispatch_tx_packet(packet);
    _mdns_free_tx_packet(packet);
}

int main(int argc, char **argv)
{
    if (argc < 3) {
        return 2;
    }
    box = argv[1];
    const char *what = argv[2];
    start();
    mdns_srv_item_t *services[] = {&service_item};
    if (strcmp(what, "query") == 0 && argc == 6) {
        receive(argv[3], NULL, (uint16_t)atoi(argv[4]), (uint16_t)atoi(argv[5]));
    } else if (strcmp(what, "browse") == 0) {
        receive("_solite", "_tcp", MDNS_TYPE_PTR, MDNS_SERVICE_PORT);
    } else if (strcmp(what, "probe") == 0 || strcmp(what, "announce") == 0) {
        mdns_tx_packet_t *probe = _mdns_create_probe_packet(0, MDNS_IP_PROTOCOL_V4, services, 1, true, true);
        if (strcmp(what, "probe") == 0) {
            _mdns_dispatch_tx_packet(probe);
        } else {
            mdns_tx_packet_t *announce = _mdns_create_announce_from_probe(probe);
            _mdns_dispatch_tx_packet(announce);
        }
    } else if (strcmp(what, "bye") == 0) {
        _mdns_pcb_send_bye(0, MDNS_IP_PROTOCOL_V4, services, 1, true);
    } else if (strcmp(what, "twice") == 0) {
        twice();
    } else if (strcmp(what, "full") == 0) {
        full();
    } else {
        return 2;
    }
    fflush(stdout);
    return 0;
}
