package main

import (
	"encoding/json"
	"fmt"
	"math"
	"net"
	"sort"
	"strings"
	"time"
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


func benchUdp() {
	srvAddr, _ := net.ResolveUDPAddr("udp", "127.0.0.1:0")
	srv, _ := net.ListenUDP("udp", srvAddr)
	defer srv.Close()
	const total = 5000
	const warmup = 50
	done := make(chan struct{})
	go func() {
		defer close(done)
		buf := make([]byte, 1024)
		for i := 0; i < total+warmup; i++ {
			n, addr, err := srv.ReadFromUDP(buf)
			if err != nil {
				return
			}
			srv.WriteToUDP(buf[:n], addr)
		}
	}()

	cli, _ := net.DialUDP("udp", nil, srv.LocalAddr().(*net.UDPAddr))
	defer cli.Close()
	payload := []byte(strings.Repeat("0123456789abcdef", 4))
	buf := make([]byte, 1024)

	for i := 0; i < warmup; i++ {
		cli.Write(payload)
		cli.Read(buf)
	}

	errors := 0
	dropped := 0
	lats := make([]float64, 0, total)
	tStart := time.Now()
	for i := 0; i < total; i++ {
		t0 := time.Now()
		if _, err := cli.Write(payload); err != nil {
			dropped++
			errors++
			continue
		}
		n, err := cli.Read(buf)
		lats = append(lats, float64(time.Since(t0).Nanoseconds())/1000.0)
		if err != nil {
			dropped++
			errors++
		} else if n != 64 {
			errors++
		}
	}
	elapsedMs := float64(time.Since(tStart).Nanoseconds()) / 1e6
	<-done
	printLatency("udp", total, errors, dropped, elapsedMs, lats)
}


func main() {
	benchUdp()
}
