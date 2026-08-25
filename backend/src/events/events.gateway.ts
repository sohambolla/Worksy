import {
  WebSocketGateway,
  WebSocketServer,
  SubscribeMessage,
  OnGatewayConnection,
  OnGatewayDisconnect,
} from '@nestjs/websockets';
import { Server, Socket } from 'socket.io';
import { Logger } from '@nestjs/common';

@WebSocketGateway({
  cors: {
    origin: '*',
  },
})
export class EventsGateway implements OnGatewayConnection, OnGatewayDisconnect {
  @WebSocketServer()
  server!: Server;

  private readonly logger = new Logger(EventsGateway.name);

  handleConnection(client: Socket) {
    this.logger.log(`Client connected: ${client.id}`);
  }

  handleDisconnect(client: Socket) {
    this.logger.log(`Client disconnected: ${client.id}`);
  }

  @SubscribeMessage('join_employee_room')
  handleJoinRoom(client: Socket, employeeId: string) {
    client.join(`emp_${employeeId}`);
    this.logger.log(`Client ${client.id} joined room emp_${employeeId}`);
    return { status: 'joined', room: `emp_${employeeId}` };
  }

  notifyAttendanceUpdate(employeeId: string, data: any) {
    if (this.server) {
      this.server.to(`emp_${employeeId}`).emit('attendance_updated', data);
      this.server.emit('admin_attendance_feed', { employeeId, ...data });
    }
  }

  notifyLeaveUpdate(employeeId: string, data: any) {
    if (this.server) {
      this.server.to(`emp_${employeeId}`).emit('leave_updated', data);
    }
  }

  notifyRegularizationUpdate(employeeId: string, data: any) {
    if (this.server) {
      this.server.to(`emp_${employeeId}`).emit('regularization_updated', data);
    }
  }

  notifyAnnouncement(data: any) {
    if (this.server) {
      this.server.emit('new_announcement', data);
    }
  }
}
