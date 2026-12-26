package main

import (
	"bytes"
	"fmt"
	"io"
	"math"
	"net"
	"net/http"
	"sort"
	"sync"
	"time"
)

func fmt2(v float64) float64 {
	return math.Round(v*100) / 100
}

func pct(sorted []float64, p float64) float64 {
	if len(sorted) == 0 {
		return 0
	}
	return sorted[int(math.Floor(float64(len(sorted)-1)*p))]
}

func printLatencyJson(bench string, ops, errors, dropped int, elapsedMs float64, latsUs []float64) {
	sort.Float64s(latsUs)
	opsSec := 0.0
	if elapsedMs > 0 {
		opsSec = float64(ops) * 1000.0 / elapsedMs
	}
	fmt.Printf(`{"bench":%q,"ops":%d,"errors":%d,"dropped":%d,"elapsed_ms":%.2f,"ops_per_sec":%.2f,"p50_us":%.2f,"p95_us":%.2f,"p99_us":%.2f,"p999_us":%.2f}`+"\n",
		bench, ops, errors, dropped, elapsedMs, opsSec,
		pct(latsUs, 0.5), pct(latsUs, 0.95), pct(latsUs, 0.99), pct(latsUs, 0.999))
}


func benchStressHttpStorm() {
	p64 := bytes.Repeat([]byte("a"), 64)
	p1k := bytes.Repeat([]byte("b"), 1024)
	p4k := bytes.Repeat([]byte("c"), 4096)
	p16k := bytes.Repeat([]byte("d"), 16384)
	mux := http.NewServeMux()
	mux.HandleFunc("/payload", func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Query().Get("size") {
		case "16384":
			w.Write(p16k)
		case "4096":
			w.Write(p4k)
		case "1024":
			w.Write(p1k)
		default:
			w.Write(p64)
		}
	})
	ln, _ := net.Listen("tcp", "127.0.0.1:0")
	srv := &http.Server{Handler: mux}
	go srv.Serve(ln)
	base := "http://" + ln.Addr().String()

	const clients = 128
	const perClient = 100
	const total = clients * perClient
	sizes := []int{64, 1024, 4096, 16384}
	allLats := make([]float64, total)
	var errCount int64
	var dropCount int64
	var errMu sync.Mutex

	tStart := time.Now()
	var wg sync.WaitGroup
	for c := 0; c < clients; c++ {
		wg.Add(1)
		go func(cid int) {
			defer wg.Done()
			tr := &http.Transport{MaxIdleConnsPerHost: 1}
			cl := &http.Client{Transport: tr}
			defer tr.CloseIdleConnections()
			localErr := int64(0)
			localDrop := int64(0)
			for i := 0; i < perClient; i++ {
				sz := sizes[(cid+i)%4]
				t0 := time.Now()
				resp, err := cl.Get(fmt.Sprintf("%s/payload?size=%d&i=%d", base, sz, i))
				allLats[cid*perClient+i] = float64(time.Since(t0).Nanoseconds()) / 1e3
				if err != nil {
					localDrop++
					localErr++
					continue
				}
				body, rerr := io.ReadAll(resp.Body)
				resp.Body.Close()
				if rerr != nil {
					localDrop++
					localErr++
				} else if resp.StatusCode != 200 || len(body) != sz {
					localErr++
				}
			}
			if localErr > 0 || localDrop > 0 {
				errMu.Lock()
				errCount += localErr
				dropCount += localDrop
				errMu.Unlock()
			}
		}(c)
	}
	wg.Wait()
	elapsedMs := float64(time.Since(tStart).Nanoseconds()) / 1e6
	srv.Close()
	printLatencyJson("stress_http_storm", total, int(errCount), int(dropCount), elapsedMs, allLats)
}


func main() {
	benchStressHttpStorm()
}
