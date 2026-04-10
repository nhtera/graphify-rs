package main

import "fmt"

// NOTE: HTTP server with lifecycle management
type Server struct {
	port int
}

func NewServer(port int) *Server {
	return &Server{port: port}
}

func (s *Server) Start() {
	fmt.Printf("Listening on :%d\n", s.port)
}

func (s *Server) Stop() {
	fmt.Println("stopped")
}

func main() {
	s := NewServer(8080)
	s.Start()
}
