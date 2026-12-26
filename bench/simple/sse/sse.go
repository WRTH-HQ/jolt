package main

import (
	"bufio"
	"context"
	"encoding/json"
	"fmt"
	"math"
	"net"
	"net/http"
	"strings"
	"time"
)

func round2(v float64) float64 { return math.Round(v*100) / 100 }

func benchSse() {
	mux := http.NewServeMux()
	mux.HandleFunc("/sse", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/event-stream")
		w.Header().Set("Cache-Control", "no-cache")
		flusher, _ := w.(http.Flusher)
		for i := 0; i < 2000; i++ {
			fmt.Fprintf(w, "id: %d\nevent: tick\ndata: {\"seq\":%d,\"msg\":\"jolt-sse-benchmark-payload-0123456789\"}\n\n", i, i)
			if i%64 == 63 && flusher != nil {
				flusher.Flush()
			}
		}
		if flusher != nil {
			flusher.Flush()
		}
	})
	ln, _ := net.Listen("tcp", "127.0.0.1:0")
	srv := &http.Server{Handler: mux}
	go srv.Serve(ln)
	defer srv.Shutdown(context.Background())

	tStart := time.Now()
	resp, err := http.Get(fmt.Sprintf("http://%s/sse", ln.Addr().String()))
	if err != nil {
		panic(err)
	}
	sc := bufio.NewScanner(resp.Body)
	count, errors, dropped := 0, 0, 0
	ev, data := "", ""
	for sc.Scan() {
		line := sc.Text()
		if line == "" {
			if ev != "" || data != "" {
				if ev != "tick" || len(data) == 0 {
					errors++
				}
				count++
				ev, data = "", ""
			}
			continue
		}
		if strings.HasPrefix(line, "event:") {
			ev = strings.TrimSpace(line[6:])
		} else if strings.HasPrefix(line, "data:") {
			data += strings.TrimSpace(line[5:])
		}
	}
	if sc.Err() != nil {
		dropped++
	}
	resp.Body.Close()
	elapsedMs := float64(time.Since(tStart).Nanoseconds()) / 1e6
	if count != 2000 {
		if dropped == 0 {
			dropped++
		}
		errors += 2000 - count
	}
	opsSec := float64(count) * 1000.0 / elapsedMs
	b, _ := json.Marshal(map[string]any{
		"bench": "sse", "ops": count, "errors": errors, "dropped": dropped,
		"elapsed_ms": round2(elapsedMs), "ops_per_sec": round2(opsSec),
		"p50_us": 0, "p95_us": 0, "p99_us": 0,
	})
	fmt.Println(string(b))
}


func main() {
	benchSse()
}
