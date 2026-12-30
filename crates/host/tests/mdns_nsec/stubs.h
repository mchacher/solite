/*
 * The little of ESP-IDF that vendor/mdns/mdns.c needs to compile on the computer (spec 125).
 * Every ESP-IDF header it includes is this file (../mdns_nsec.rs writes those names).
 */
#pragma once

#include <assert.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/param.h>

typedef int32_t esp_err_t;
#define ESP_OK 0
#define ESP_FAIL (-1)
#define ESP_ERR_NO_MEM 0x101
#define ESP_ERR_INVALID_ARG 0x102
#define ESP_ERR_INVALID_STATE 0x103
#define ESP_ERR_INVALID_SIZE 0x104
#define ESP_ERR_NOT_FOUND 0x105
#define ESP_ERR_NOT_SUPPORTED 0x106
#define ESP_ERR_TIMEOUT 0x107

#define ESP_IDF_VERSION_VAL(major, minor, patch) ((major << 16) | (minor << 8) | patch)
#define ESP_IDF_VERSION ESP_IDF_VERSION_VAL(5, 5, 0)

#define ESP_LOGE(tag, ...) ((void)(tag))
#define ESP_LOGW(tag, ...) ((void)(tag))
#define ESP_LOGI(tag, ...) ((void)(tag))
#define ESP_LOGD(tag, ...) ((void)(tag))
#define ESP_LOGV(tag, ...) ((void)(tag))
#define ESP_ERROR_CHECK(x) ((void)(x))
#define ESP_RETURN_ON_FALSE(condition, code, tag, ...) \
    do { if (!(condition)) { return (code); } } while (0)
#define ESP_RETURN_ON_ERROR(x, tag, ...) \
    do { esp_err_t err_ = (x); if (err_ != ESP_OK) { return err_; } } while (0)
#define ESP_GOTO_ON_ERROR(x, label, tag, ...) \
    do { esp_err_t err_ = (x); if (err_ != ESP_OK) { ret = err_; goto label; } } while (0)
#define ESP_GOTO_ON_FALSE(condition, code, label, tag, ...) \
    do { if (!(condition)) { ret = (code); goto label; } } while (0)

/* FreeRTOS: one thread, so locks are always free and no task is ever made. */
typedef void *SemaphoreHandle_t;
typedef void *QueueHandle_t;
typedef void *TaskHandle_t;
typedef int BaseType_t;
typedef uint32_t TickType_t;
typedef uint32_t StackType_t;
typedef int StaticTask_t;
#define pdTRUE 1
#define pdFALSE 0
#define pdPASS 1
#define pdFAIL 0
#define portMAX_DELAY 0xffffffffu
#define portTICK_PERIOD_MS 1
#define pdMS_TO_TICKS(ms) (ms)
#define ESP_TASK_PRIO_MAX 25
#define ESP_TASKD_EVENT_PRIO 20
uint32_t xTaskGetTickCount(void);
uint32_t esp_random(void);
#define xSemaphoreTake(s, t) pdTRUE
#define xSemaphoreGive(s) pdTRUE
#define xSemaphoreCreateMutex() ((void *)1)
#define xSemaphoreCreateBinary() ((void *)1)
#define vSemaphoreDelete(s) ((void)(s))
#define xQueueCreate(n, size) ((void *)1)
#define xQueueSend(q, item, t) pdFALSE
#define xQueueReceive(q, item, t) pdFALSE
#define vQueueDelete(q) ((void)(q))
#define vTaskDelay(t) ((void)(t))
#define vTaskDelete(t) ((void)(t))
#define xTaskGetCurrentTaskHandle() ((void *)1)
#define xTaskNotifyGive(t) ((void)(t))
#define ulTaskNotifyTake(clear, t) 0
#define xTaskCreatePinnedToCore(...) pdFAIL
#define xTaskCreateStaticPinnedToCore(...) NULL

typedef void *esp_timer_handle_t;
typedef struct {
    void (*callback)(void *);
    void *arg;
    int dispatch_method;
    const char *name;
    bool skip_unhandled_events;
} esp_timer_create_args_t;
#define ESP_TIMER_TASK 0
#define esp_timer_create(args, handle) ((void)(args), ESP_FAIL)
#define esp_timer_start_periodic(t, p) ESP_FAIL
#define esp_timer_stop(t) ESP_OK
#define esp_timer_delete(t) ESP_OK

/* lwIP's buffer, as the component reads it. */
struct pbuf {
    struct pbuf *next;
    void *payload;
    uint16_t tot_len;
    uint16_t len;
};

/* esp_netif */
typedef struct esp_netif_obj esp_netif_t;
typedef struct {
    uint32_t addr;
} esp_ip4_addr_t;
typedef struct esp_ip6_addr {
    uint32_t addr[4];
    uint8_t zone;
} esp_ip6_addr_t;
typedef struct {
    union {
        esp_ip6_addr_t ip6;
        esp_ip4_addr_t ip4;
    } u_addr;
    uint8_t type;
} esp_ip_addr_t;
typedef struct {
    esp_ip4_addr_t ip;
    esp_ip4_addr_t netmask;
    esp_ip4_addr_t gw;
} esp_netif_ip_info_t;
#define ESP_IPADDR_TYPE_V4 0u
#define ESP_IPADDR_TYPE_V6 6u
#define ESP_IPADDR_TYPE_ANY 46u
#define ESP_IP4ADDR_INIT(a, b, c, d) {.type = ESP_IPADDR_TYPE_V4, .u_addr = {.ip4 = {.addr = \
    ((uint32_t)(d) << 24) | ((uint32_t)(c) << 16) | ((uint32_t)(b) << 8) | (uint32_t)(a)}}}
#define ESP_IP6ADDR_INIT(a, b, c, d) {.type = ESP_IPADDR_TYPE_V6, .u_addr = {.ip6 = {.addr = {a, b, c, d}}}}
#define esp_netif_ip_addr_copy(dest, src) (*(dest) = *(src))
#define IPSTR "%d.%d.%d.%d"
#define IP2STR(a) 0, 0, 0, 0
#define IPV6STR "%x"
#define IPV62STR(a) 0
esp_netif_t *esp_netif_get_handle_from_ifkey(const char *key);
esp_err_t esp_netif_get_ip_info(esp_netif_t *netif, esp_netif_ip_info_t *info);
int esp_netif_get_all_ip6(esp_netif_t *netif, esp_ip6_addr_t ip6s[]);
esp_err_t esp_netif_get_ip6_linklocal(esp_netif_t *netif, esp_ip6_addr_t *ip6);
#define esp_netif_next_unsafe(netif) ((esp_netif_t *)NULL)
#define esp_netif_get_netif_impl_name(netif, name) ESP_FAIL

/* esp_event */
typedef const char *esp_event_base_t;
#define ESP_EVENT_ANY_ID (-1)
#define esp_event_handler_register(base, id, handler, arg) ESP_OK
#define esp_event_handler_unregister(base, id, handler) ESP_OK

typedef int esp_netif_dhcp_status_t;
#define ESP_NETIF_DHCP_STOPPED 2
#define esp_netif_dhcpc_get_status(netif, status) (*(status) = 0, ESP_FAIL)
extern const char *IP_EVENT;
extern const char *WIFI_EVENT;
extern const char *ETH_EVENT;
#define IP_EVENT_STA_GOT_IP 0
#define IP_EVENT_ETH_GOT_IP 4
#define IP_EVENT_GOT_IP6 6
typedef struct {
    esp_netif_t *esp_netif;
} ip_event_got_ip6_t;
#define esp_ip4_addr1_16(ip) 0
#define esp_ip4_addr2_16(ip) 0
#define esp_ip4_addr3_16(ip) 0
#define esp_ip4_addr4_16(ip) 0
