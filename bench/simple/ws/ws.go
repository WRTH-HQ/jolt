package main

import (
	"context"
	"encoding/json"
	"fmt"
	"math"
	"net"
	"net/http"
	"sort"
	"strings"
	"time"

	"github.com/gorilla/websocket"
)

func round2(v float64) float64 { return math.Round(v*100) / 100 }

func pct(sorted []float64, p float64) float64 {
	if len(sorted) == 0 {
		return 0
	}
	idx := int(math.Floor(float64(len(sorted)-1) * p))
	return sorted[idx]
}

func printLatency(bench string, ops, errors, dropped int, elapsedMs float64, lats []float64) {
	sort.Float64s(lats)
	opsSec := 0.0
	if elapsedMs > 0 {
		opsSec = float64(ops) * 1000.0 / elapsedMs
	}
	b, _ := json.Marshal(map[string]any{
		"bench":       bench,
		"ops":         ops,
		"errors":      errors,
		"dropped":     dropped,
		"elapsed_ms":  round2(elapsedMs),
		"ops_per_sec": round2(opsSec),
		"p50_us":      round2(pct(lats, 0.50)),
		"p95_us":      round2(pct(lats, 0.95)),
		"p99_us":      round2(pct(lats, 0.99)),
	})
	fmt.Println(string(b))
}

var itemPad = strings.Repeat("0123456789abcdef", 6)


func benchWs() {
	upgrader := websocket.Upgrader{}
	mux := http.NewServeMux()
	mux.HandleFunc("/ws", func(w http.ResponseWriter, r *http.Request) {
		c, err := upgrader.Upgrade(w, r, nil)
		if err != nil {
			return
		}
		defer c.Close()
		for {
			mt, msg, err := c.ReadMessage()
			if err != nil {
				break
			}
			if err := c.WriteMessage(mt, msg); err != nil {
				break
			}
		}
	})
	ln, _ := net.Listen("tcp", "127.0.0.1:0")
	srv := &http.Server{Handler: mux}
	go srv.Serve(ln)
	defer srv.Shutdown(context.Background())

	c, _, err := websocket.DefaultDialer.Dial(fmt.Sprintf("ws://%s/ws", ln.Addr().String()), nil)
	if err != nil {
		panic(err)
	}
	defer c.Close()
	payload := []byte(strings.Repeat("0123456789abcdef", 16))

	for i := 0; i < 50; i++ {
		c.WriteMessage(websocket.TextMessage, payload)
		c.ReadMessage()
	}

	const total = 2000
	errors := 0
	dropped := 0
	lats := make([]float64, 0, total)
	tStart := time.Now()
	for i := 0; i < total; i++ {
		t0 := time.Now()
		if err := c.WriteMessage(websocket.TextMessage, payload); err != nil {
			dropped++
			errors += total - i
			break
		}
		_, msg, err := c.ReadMessage()
		lats = append(lats, float64(time.Since(t0).Nanoseconds())/1000.0)
		if err != nil {
			dropped++
			errors += total - i
			break
		}
		if len(msg) != 256 {
			errors++
		}
	}
	elapsedMs := float64(time.Since(tStart).Nanoseconds()) / 1e6
	printLatency("ws", total, errors, dropped, elapsedMs, lats)
}


func main() {
	benchWs()
}
