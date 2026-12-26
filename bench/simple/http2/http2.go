package main

import (
	"bytes"
	"context"
	"crypto/tls"
	"encoding/json"
	"fmt"
	"io"
	"math"
	"net"
	"net/http"
	"sort"
	"strings"
	"sync"
	"time"

	"golang.org/x/net/http2"
	"golang.org/x/net/http2/h2c"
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


func benchHttp2(batches, concurrency int) {
	mux := http.NewServeMux()
	mux.HandleFunc("/item", func(w http.ResponseWriter, r *http.Request) {
		id := r.URL.Query().Get("i")
		if id == "" {
			id = "0"
		}
		w.Header().Set("Content-Type", "text/plain")
		fmt.Fprintf(w, "item:%s:%s", id, itemPad)
	})
	h2s := &http2.Server{}
	ln, _ := net.Listen("tcp", "127.0.0.1:0")
	srv := &http.Server{Handler: h2c.NewHandler(mux, h2s)}
	go srv.Serve(ln)
	defer srv.Shutdown(context.Background())

	tr := &http2.Transport{
		AllowHTTP: true,
		DialTLSContext: func(ctx context.Context, network, addr string, _ *tls.Config) (net.Conn, error) {
			var d net.Dialer
			return d.DialContext(ctx, network, addr)
		},
		DisableCompression: true,
	}
	client := &http.Client{Transport: tr}
	base := fmt.Sprintf("http://%s", ln.Addr().String())

	doBatch := func(b int) (float64, int, int) {
		t0 := time.Now()
		var wg sync.WaitGroup
		var mu sync.Mutex
		errs := 0
		drops := 0
		for c := 0; c < concurrency; c++ {
			wg.Add(1)
			go func(idx int) {
				defer wg.Done()
				resp, err := client.Get(fmt.Sprintf("%s/item?i=%d", base, idx))
				if err != nil {
					mu.Lock()
					drops++
					errs++
					mu.Unlock()
					return
				}
				body, rerr := io.ReadAll(resp.Body)
				resp.Body.Close()
				if rerr != nil {
					mu.Lock()
					drops++
					errs++
					mu.Unlock()
				} else if resp.StatusCode != 200 || !bytes.HasPrefix(body, []byte("item:")) {
					mu.Lock()
					errs++
					mu.Unlock()
				}
			}(b*concurrency + c)
		}
		wg.Wait()
		return float64(time.Since(t0).Nanoseconds()) / 1000.0, errs, drops
	}

	doBatch(0)

	total := batches * concurrency
	errors := 0
	dropped := 0
	lats := make([]float64, 0, total)
	tStart := time.Now()
	for b := 0; b < batches; b++ {
		dtUs, errs, drops := doBatch(b)
		errors += errs
		dropped += drops
		for c := 0; c < concurrency; c++ {
			lats = append(lats, dtUs)
		}
	}
	elapsedMs := float64(time.Since(tStart).Nanoseconds()) / 1e6
	tr.CloseIdleConnections()
	printLatency("http2", total, errors, dropped, elapsedMs, lats)
}


func main() {
	benchHttp2(250, 8)
}
